//! The session's Timeline in the right panel: reading its log, filtering, searching and the
//! Markdown export.

use super::{App, Msg};
use crate::panel::PanelTab;
use dawsha_timeline::session_timeline::parse_log_file;
use dawsha_timeline::timeline::{TimelineEvent, TimelineFilter};
use iced::Task;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(3);

#[derive(Debug, Default)]
pub struct Timeline {
    pub events: Vec<TimelineEvent>,
    pub filter: Filter,
    pub search: String,
    /// The pane the events were read for.
    session: Option<u64>,
    pub loaded_at: Option<Instant>,
    /// The log that was read and its size then, so an unchanged one is not read again.
    read: Option<LogMark>,
    loading: bool,
}

/// A session log and the size it had when it was read.
pub type LogMark = (std::path::PathBuf, u64);
/// The events of a log that grew, or none when it is as it was.
pub type Loaded = Result<Option<(LogMark, Vec<TimelineEvent>)>, String>;

/// Which events are listed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Prompts,
    Edits,
    Commands,
    Approvals,
    Tests,
}

impl Filter {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::All, "All"),
        (Self::Prompts, "Prompts"),
        (Self::Edits, "Edits"),
        (Self::Commands, "Commands"),
        (Self::Approvals, "Approvals"),
        (Self::Tests, "Tests"),
    ];

    fn kinds(self) -> TimelineFilter {
        match self {
            Self::All => TimelineFilter::All,
            Self::Prompts => TimelineFilter::Prompts,
            Self::Edits => TimelineFilter::Edits,
            Self::Commands => TimelineFilter::Commands,
            Self::Approvals => TimelineFilter::Approvals,
            Self::Tests => TimelineFilter::Tests,
        }
    }
}

impl Timeline {
    /// The events the filter and the search keep, oldest first.
    pub fn shown(&self) -> Vec<TimelineEvent> {
        let kept = dawsha_timeline::timeline::filter_events(&self.events, self.filter.kinds());
        if self.search.trim().is_empty() {
            return kept;
        }
        dawsha_timeline::timeline::search_events(&kept, &self.search)
            .into_iter()
            .filter_map(|at| kept.get(at).cloned())
            .collect()
    }
}

#[derive(Debug, Clone)]
pub enum TimelineMsg {
    /// Open the Timeline of the focused session.
    Open,
    Loaded(u64, Loaded),
    Filter(Filter),
    Search(String),
    Export,
    Exported(Result<Option<String>, String>),
}

fn focused(app: &App) -> Option<u64> {
    app.panes.get(app.focused).map(|p| p.snapshot.session.0)
}

/// Reads the focused session's log when the Timeline is on screen and due.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let shown = app.panel.open && app.panel.tab == PanelTab::Timeline;
    let state = &app.panel.timeline;
    let due = state.session != focused(app)
        || state
            .loaded_at
            .is_none_or(|at| now.saturating_duration_since(at) >= EVERY);
    if shown && due && !state.loading {
        read(app)
    } else {
        Task::none()
    }
}

fn read(app: &mut App) -> Task<Msg> {
    let session = focused(app);
    if app.panel.timeline.session != session {
        app.panel.timeline.events.clear();
        app.panel.timeline.read = None;
        app.panel.timeline.session = session;
    }
    let request = app
        .panes
        .get(app.focused)
        .and_then(super::session::request_for);
    let (Some(session), Some(request), Some(homes)) =
        (session, request, app.locations.sessions.clone())
    else {
        app.panel.timeline.loaded_at = Some(Instant::now());
        return Task::none();
    };
    app.panel.timeline.loading = true;
    let before = app.panel.timeline.read.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let mut find = dawsha_sessions::timeline::log_locator(homes);
                let Some(path) = find(&request) else {
                    return Ok(None);
                };
                let failed = |_| "The session log could not be read.".to_owned();
                let size = std::fs::metadata(&path).map_err(failed)?.len();
                let mark = (path, size);
                if before.as_ref() == Some(&mark) {
                    return Ok(None);
                }
                let events = parse_log_file(request.agent, &mark.0, size).map_err(failed)?;
                Ok(Some((mark, events)))
            })
            .await
            .unwrap_or_else(|_| Err("The session log could not be read.".to_owned()))
        },
        move |events| Msg::Timeline(TimelineMsg::Loaded(session, events)),
    )
}

fn markdown(title: &str, events: &[TimelineEvent]) -> String {
    let mut out = format!("# Timeline: {title}\n\n");
    for event in events {
        out.push_str(&format!(
            "- {} {:?}: {}\n",
            clock(event.at),
            event.kind,
            event.text.replace('\n', " ")
        ));
    }
    out
}

/// The local date and time of an event.
pub fn clock(at_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at_ms)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%d %b %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

fn export(app: &App) -> Task<Msg> {
    let title = app
        .panes
        .get(app.focused)
        .map_or_else(String::new, |p| p.name.clone());
    let text = markdown(&title, &app.panel.timeline.shown());
    Task::perform(
        async move {
            // The system dialog asks before it replaces a file.
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Export the timeline")
                .set_file_name("timeline.md")
                .add_filter("Markdown", &["md"])
                .save_file()
                .await;
            let Some(picked) = picked else {
                return Ok(None);
            };
            let target = picked.path().to_path_buf();
            if !dawsha_core::local_path::is_local(&target) {
                return Err("Network and device paths are not used.".to_owned());
            }
            crate::timeline_tools::write_export(&target, &text)?;
            Ok(Some(target.display().to_string()))
        },
        |done| Msg::Timeline(TimelineMsg::Exported(done)),
    )
}

pub(super) fn update(app: &mut App, message: TimelineMsg) -> Task<Msg> {
    match message {
        TimelineMsg::Open => {
            app.panel.timeline.loaded_at = None;
            let tab = super::update(app, Msg::SelectTab(PanelTab::Timeline));
            if app.panel.open {
                return tab;
            }
            return Task::batch([tab, super::update(app, Msg::TogglePanel)]);
        }
        TimelineMsg::Loaded(session, events) => {
            let state = &mut app.panel.timeline;
            state.loading = false;
            state.loaded_at = Some(Instant::now());
            if state.session == Some(session) {
                match events {
                    Ok(Some((mark, events))) => {
                        state.events = events;
                        state.read = Some(mark);
                    }
                    Ok(None) => {}
                    Err(error) => app.status = error,
                }
            }
        }
        TimelineMsg::Filter(filter) => app.panel.timeline.filter = filter,
        TimelineMsg::Search(text) => app.panel.timeline.search = text,
        TimelineMsg::Export => return export(app),
        TimelineMsg::Exported(Ok(Some(path))) => app.status = format!("Exported to {path}"),
        TimelineMsg::Exported(Ok(None)) => {}
        TimelineMsg::Exported(Err(error)) => app.status = error,
    }
    Task::none()
}
