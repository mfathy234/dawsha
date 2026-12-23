//! The snapshot side of layouts: taking one when it is due and reading the list, both off the window's thread.

use super::layouts::{current, Dialog, LayoutMsg};
use super::{App, Msg};
use chrono::{Local, TimeZone};
use dawsha_store::layout_snapshots::LayoutSnapshot;
use iced::Task;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The first snapshot waits for the sessions to arrive and be matched.
const FIRST_CAPTURE: Duration = Duration::from_secs(15);
/// How often a snapshot is offered to the store, which keeps its own fifteen minutes.
const CAPTURE_EVERY: Duration = Duration::from_secs(60);

pub(super) fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// A time as the restore list writes it, in local time.
pub fn when(at: i64, pattern: &str) -> String {
    Local
        .timestamp_millis_opt(at)
        .single()
        .map_or_else(String::new, |time| time.format(pattern).to_string())
}

/// The name a snapshot goes by in the question and on its button.
pub fn snapshot_name(at: i64) -> String {
    format!("Layout from {}", when(at, "%-d %b, %-I:%M %p"))
}

/// Offers a snapshot when one is due. It costs a clock comparison on every other tick.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.layouts.store.is_none() || app.panes.is_empty() {
        return Task::none();
    }
    let Some(due) = app.layouts.next_capture else {
        app.layouts.next_capture = Some(now + FIRST_CAPTURE);
        return Task::none();
    };
    if now < due {
        return Task::none();
    }
    app.layouts.next_capture = Some(now + CAPTURE_EVERY);
    let Some(store) = app.layouts.store.clone() else {
        return Task::none();
    };
    let enabled = app.settings.agent_status.layout_snapshots;
    let workspace = current(app, false);
    crate::work::perform(
        async move {
            let mut store = store.lock().map_err(|_| "it is busy".to_string())?;
            store
                .capture(enabled, &workspace, now_millis())
                .map_err(|error| error.to_string())
        },
        |result| Msg::Layouts(LayoutMsg::Captured(result)),
    )
}

pub(super) fn set_aside_note(kept: &Path) -> String {
    format!(
        "The layout snapshot file could not be read. It was kept as {}",
        kept.display()
    )
}

pub(super) fn read_list(app: &mut App) -> Task<Msg> {
    app.layouts.list_request += 1;
    let request = app.layouts.list_request;
    let Some(store) = app.layouts.store.clone() else {
        return Task::done(Msg::Layouts(LayoutMsg::Listed(
            request,
            Ok((Vec::new(), None)),
        )));
    };
    crate::work::perform(
        async move {
            let store = store.lock().map_err(|_| "it is busy".to_string())?;
            store.read().map_err(|error| error.to_string())
        },
        move |result| Msg::Layouts(LayoutMsg::Listed(request, result)),
    )
}

pub(super) fn listed(
    app: &mut App,
    result: Result<(Vec<LayoutSnapshot>, Option<PathBuf>), String>,
) {
    match result {
        Ok((_, Some(kept))) => app.status = set_aside_note(&kept),
        Ok((list, None)) if list.is_empty() => {
            app.status = "No earlier layouts yet. Open panes are saved every 15 minutes.".into();
        }
        Ok((list, None)) => app.layouts.dialog = Some(Dialog::Earlier(list)),
        Err(error) => app.status = format!("Could not read earlier layouts: {error}"),
    }
}
