//! Notifications for sessions that need the user: the scan that decides what to record and show, the delivery
//! off the window's thread, and the window's response to a clicked toast.

use super::{App, Msg};
use crate::notify::{append_history, needs_entry, needs_text, NeedsEvents};
use crate::notify_toast;
use crate::pane::{Pane, STATUS_TAIL_ROWS};
use dawsha_core::ids::SessionId;
use dawsha_status::rules::RuleState;
use dawsha_system::NotificationText;
use iced::Task;

/// One pane's notification for this scan: what to record, and what to show.
pub struct NeedsAlert {
    session: SessionId,
    title: String,
    project: Option<String>,
    events: NeedsEvents,
    text: NotificationText,
}

/// Decides, for each pane, whether it started waiting or should be announced, and delivers those notices off the
/// window's thread. Nothing is shown while the window is focused on the pane that is waiting.
pub(super) fn needs_scan(app: &mut App) -> Task<Msg> {
    let open: Vec<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    app.needs.retain(&open);
    let mut alerts = Vec::new();
    for (index, pane) in app.panes.iter().enumerate() {
        let waiting = pane.activity == Some(RuleState::Blocked);
        let events = app.needs.observe(
            pane.snapshot.session,
            waiting,
            app.window_focused,
            index == app.focused,
        );
        if events.record || events.toast {
            alerts.push(alert(pane, events));
        }
    }
    if alerts.is_empty() {
        return Task::none();
    }
    // The preview keeps its own history: the Electron app may be running and writing its file.
    let folder = dawsha_supervisor::paths::data_dir();
    let now = crate::services::now_millis();
    let show_toasts = app.settings.notify_needs;
    Task::perform(
        async move { deliver(&folder, alerts, show_toasts, now) },
        Msg::Notified,
    )
}

fn alert(pane: &Pane, events: NeedsEvents) -> NeedsAlert {
    let project = pane
        .launch
        .as_ref()
        .and_then(|launch| folder_name(&launch.cwd));
    let lines = &pane.snapshot.lines;
    let tail = lines
        .iter()
        .skip(lines.len().saturating_sub(STATUS_TAIL_ROWS))
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    let agent = pane.kind.agent().unwrap_or("shell");
    NeedsAlert {
        session: pane.snapshot.session,
        title: pane.name.clone(),
        project: project.clone(),
        events,
        text: needs_text(&pane.name, project.as_deref(), agent, &tail),
    }
}

/// The last folder of a launch folder, for the project name in notices.
fn folder_name(cwd: &str) -> Option<String> {
    cwd.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// Writes the history lines and shows the toasts, one after the other. Every failure is reported, not just the first.
fn deliver(
    folder: &std::path::Path,
    alerts: Vec<NeedsAlert>,
    show_toasts: bool,
    now: i64,
) -> Result<(), String> {
    let mut failures = Vec::new();
    for alert in &alerts {
        if alert.events.record {
            let entry = |id| {
                needs_entry(
                    id,
                    &alert.title,
                    alert.project.as_deref(),
                    alert.session,
                    now,
                )
            };
            if let Err(e) = append_history(folder, entry) {
                failures.push(e);
            }
        }
        if alert.events.toast && show_toasts {
            if let Err(e) = notify_toast::show(&alert.text, false, alert.session.0) {
                failures.push(e);
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join(" "))
    }
}

/// Focuses the pane of each toast the user clicked, and brings the window to the front.
pub(super) fn notify_clicks(app: &App) -> Task<Msg> {
    let clicks = notify_toast::take_clicks();
    if clicks.is_empty() {
        return Task::none();
    }
    let mut tasks = vec![show_window()];
    for click in clicks {
        if let Some(index) = app
            .panes
            .iter()
            .position(|p| p.snapshot.session == SessionId(click))
        {
            tasks.push(Task::done(Msg::Focus(index)));
        }
    }
    Task::batch(tasks)
}

fn show_window() -> Task<Msg> {
    iced::window::latest().then(|id| match id {
        Some(id) => Task::batch([
            iced::window::set_mode(id, iced::window::Mode::Windowed),
            iced::window::minimize(id, false),
            iced::window::gain_focus(id),
        ]),
        None => Task::none(),
    })
}
