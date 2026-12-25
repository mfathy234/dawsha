//! The session's Timeline in the right panel: reading its log, filtering, searching this session or all of
//! them, the state history behind the duration bar, and the Markdown export.

use super::{App, Msg};
use crate::frame::model::State;
use crate::panel::PanelTab;
use crate::timeline_tools::TimelineSearchReport;
use dawsha_agents::scan::Agent;
use dawsha_core::message::Message;
use dawsha_timeline::session_timeline::parse_log_file;
use dawsha_timeline::timeline::{
    relative_path, search_events, step_match, TimelineEvent, TimelineFilter, TimelineKind,
};
use iced::Task;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(3);
const DEBOUNCE: Duration = Duration::from_millis(250);
/// The most state changes kept for one session.
const STATE_CHANGES: usize = 500;
/// The newest events drawn; "Show earlier events" adds this many again.
pub const SHOWN: usize = 500;

#[derive(Debug, Default)]
pub struct Timeline {
    pub events: Vec<TimelineEvent>,
    pub filter: Filter,
    pub search: String,
    /// The pane the events were read for.
    session: Option<u64>,
    pub loaded_at: Option<Instant>,
    /// How many times "Show earlier events" was pressed.
    pub earlier: usize,
    /// The log that was read and its size then, so an unchanged one is not read again.
    read: Option<LogMark>,
    loading: bool,
    /// Searching every session instead of this one.
    pub all: bool,
    /// The match the arrows stand on.
    pub match_at: usize,
    pub insights_closed: bool,
    /// Each session's state changes since the window opened, for the duration bar.
    pub states: HashMap<u64, Vec<(i64, State)>>,
    pub everywhere: Everywhere,
    /// A session that is open in no pane, shown from its saved log.
    pub past: Option<Past>,
    /// The event a search result pointed at, to stand on once its log is read.
    target: Option<(i64, TimelineKind)>,
}

/// The search across every saved session.
#[derive(Debug, Default)]
pub struct Everywhere {
    pub report: Option<TimelineSearchReport>,
    pub searching: bool,
    pub error: Option<String>,
    pub agent: Option<Agent>,
    pub agent_menu: bool,
    /// Only the focused session's folder.
    pub this_project: bool,
    /// The search is open as its own dialog over the window.
    pub dialog: bool,
    generation: u64,
    cancel: Option<Arc<AtomicBool>>,
}

#[derive(Debug, Clone)]
pub struct Past {
    pub id: String,
    pub title: String,
    pub agent: Agent,
    pub folder: String,
    path: PathBuf,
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
    /// The events the filter keeps, oldest first.
    pub fn shown(&self) -> Vec<TimelineEvent> {
        let changes: Vec<TimelineEvent> = self
            .session
            .filter(|_| self.past.is_none())
            .and_then(|session| self.states.get(&session))
            .into_iter()
            .flatten()
            .map(|&(at, state)| TimelineEvent::new(at, TimelineKind::State, state.label()))
            .collect();
        let merged = dawsha_timeline::timeline::merge_timeline(&self.events, &changes);
        dawsha_timeline::timeline::filter_events(&merged, self.filter.kinds())
    }

    /// The match the arrows stand on, as an index into `shown`.
    pub fn current(&self, shown: &[TimelineEvent]) -> Option<usize> {
        search_events(shown, &self.search)
            .get(self.match_at)
            .copied()
    }

    fn first_match(&mut self) {
        self.match_at = 0;
    }

    fn land_on_target(&mut self) {
        let Some((at, kind)) = self.target else {
            return;
        };
        if self.events.is_empty() {
            return;
        }
        self.target = None;
        let shown = self.shown();
        let hits = search_events(&shown, &self.search);
        self.match_at = hits
            .iter()
            .position(|&index| shown[index].at == at && shown[index].kind == kind)
            .unwrap_or(0);
    }
}

#[derive(Debug, Clone)]
pub enum TimelineMsg {
    /// Open the Timeline of the focused session.
    Open,
    /// Opens or closes "Search all sessions".
    Dialog(bool),
    Loaded(u64, Loaded),
    Filter(Filter),
    Search(String),
    /// This session, or all of them.
    Scope(bool),
    /// Moves to the next match, or the one before.
    Step(bool),
    /// Enter in the search box: the next match, or with Shift the one before.
    Submit,
    /// Lists older events too.
    Earlier,
    Insights,
    AgentMenu(bool),
    Agent(Option<Agent>),
    ThisProject(bool),
    Found(u64, Result<TimelineSearchReport, String>),
    /// Opens a result: the group and, when a line of it was pressed, that line.
    OpenResult(usize, Option<usize>),
    LeavePast,
    ResumePast,
    /// Shows an edited file in the changes.
    Edit(String),
    Replay,
    Export,
    Exported(Result<Option<String>, String>),
}

fn focused(app: &App) -> Option<u64> {
    app.panes.get(app.focused).map(|p| p.snapshot.session.0)
}

/// Keeps each open session's state changes.
fn record_states(app: &mut App) {
    let states = &mut app.panel.timeline.states;
    let clocks = &app.sidebar.clocks;
    states.retain(|session, _| clocks.contains_key(session));
    for (&session, clock) in clocks {
        let list = states.entry(session).or_default();
        if list.last().is_some_and(|&(_, state)| state == clock.state) {
            continue;
        }
        let at = i64::try_from(clock.at.saturating_mul(1000)).unwrap_or(i64::MAX);
        list.push((at, clock.state));
        let extra = list.len().saturating_sub(STATE_CHANGES);
        list.drain(..extra);
    }
}

/// Reads the focused session's log when the Timeline is on screen and due.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    record_states(app);
    let shown = app.panel.open && app.panel.tab == PanelTab::Timeline;
    let state = &app.panel.timeline;
    let changed = state.past.is_none() && state.session != focused(app);
    let due = changed
        || state
            .loaded_at
            .is_none_or(|at| now.saturating_duration_since(at) >= EVERY);
    if shown && due && !state.loading {
        if changed && crate::recordings::link_records(app.link.as_ref()) {
            app.send(Message::ListRecordings);
        }
        read(app)
    } else {
        Task::none()
    }
}

fn read(app: &mut App) -> Task<Msg> {
    if let Some(past) = app.panel.timeline.past.clone() {
        return read_past(app, past);
    }
    let session = focused(app);
    if app.panel.timeline.session != session {
        app.panel.timeline.events.clear();
        app.panel.timeline.read = None;
        app.panel.timeline.session = session;
        app.panel.timeline.match_at = 0;
        app.panel.timeline.earlier = 0;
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
    let before = app.panel.timeline.read.clone();
    let agent = request.agent;
    spawn_read(app, session, agent, before, move || {
        dawsha_sessions::timeline::log_locator(homes)(&request)
    })
}

/// A past session's log never changes under the reader, so it is read by its own path.
fn read_past(app: &mut App, past: Past) -> Task<Msg> {
    let session = app.panel.timeline.session.unwrap_or(0);
    let before = app.panel.timeline.read.clone();
    let agent = match past.agent {
        Agent::Claude => dawsha_timeline::log_tail::LogAgent::Claude,
        Agent::Codex => dawsha_timeline::log_tail::LogAgent::Codex,
        Agent::Agy => dawsha_timeline::log_tail::LogAgent::Agy,
    };
    let path = past.path;
    spawn_read(app, session, agent, before, move || {
        dawsha_core::local_path::is_local(&path).then_some(path)
    })
}

fn spawn_read(
    app: &mut App,
    session: u64,
    agent: dawsha_timeline::log_tail::LogAgent,
    before: Option<LogMark>,
    find: impl FnOnce() -> Option<PathBuf> + Send + 'static,
) -> Task<Msg> {
    app.panel.timeline.loading = true;
    crate::work::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let Some(path) = find() else {
                    return Ok(None);
                };
                let failed = |_| "The session log could not be read.".to_owned();
                let size = std::fs::metadata(&path).map_err(failed)?.len();
                let mark = (path, size);
                if before.as_ref() == Some(&mark) {
                    return Ok(None);
                }
                let events = parse_log_file(agent, &mark.0, size).map_err(failed)?;
                Ok(Some((mark, events)))
            })
            .await
            .unwrap_or_else(|_| Err("The session log could not be read.".to_owned()))
        },
        move |events| Msg::Timeline(TimelineMsg::Loaded(session, events)),
    )
}

/// The folder a search limited to "this project" looks in, or every folder the person has used.
fn search_folders(app: &App) -> Vec<String> {
    let mine = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone());
    if app.panel.timeline.everywhere.this_project {
        return mine.into_iter().collect();
    }
    let mut folders: Vec<String> = mine.into_iter().collect();
    folders.extend(super::sidebar::projects(app).into_iter().map(|p| p.folder));
    folders.extend(app.settings.recent_folders.iter().cloned());
    folders
}

fn search(app: &mut App, wait: Duration) -> Task<Msg> {
    let folders = search_folders(app);
    let state = &mut app.panel.timeline;
    if let Some(cancel) = state.everywhere.cancel.take() {
        cancel.store(true, Ordering::Relaxed);
    }
    state.everywhere.generation = state.everywhere.generation.wrapping_add(1);
    state.everywhere.report = None;
    state.everywhere.error = None;
    state.everywhere.searching = false;
    let query = state.search.clone();
    if !state.all || query.trim().is_empty() {
        return Task::none();
    }
    let Some(homes) = app.locations.sessions.clone() else {
        state.everywhere.error = Some("Could not find the agent session folders.".to_owned());
        return Task::none();
    };
    let cancel = Arc::new(AtomicBool::new(false));
    state.everywhere.cancel = Some(Arc::clone(&cancel));
    state.everywhere.searching = true;
    let generation = state.everywhere.generation;
    let agent = state.everywhere.agent;
    let filter = state.filter.kinds();
    crate::work::perform(
        async move {
            tokio::time::sleep(wait).await;
            tokio::task::spawn_blocking(move || {
                let mut projects: Vec<dawsha_sessions::Project> = Vec::new();
                for folder in folders {
                    let known = projects
                        .iter()
                        .any(|p| p.folder.eq_ignore_ascii_case(&folder));
                    if known || !dawsha_core::local_path::is_local(Path::new(&folder)) {
                        continue;
                    }
                    let name = dawsha_timeline::timeline::basename(&folder).to_owned();
                    projects.push(dawsha_sessions::Project {
                        id: format!("timeline-{}", projects.len()),
                        name,
                        folder,
                    });
                }
                crate::timeline_tools::search_timelines_cancellable(
                    &homes, &projects, &query, agent, filter, &cancel,
                )
            })
            .await
            .unwrap_or_else(|_| Err("The search failed.".to_owned()))
        },
        move |found| Msg::Timeline(TimelineMsg::Found(generation, found)),
    )
}

fn open_result(app: &mut App, group: usize, hit: Option<usize>) -> Task<Msg> {
    let state = &app.panel.timeline;
    let Some(found) = state
        .everywhere
        .report
        .as_ref()
        .and_then(|report| report.groups.get(group))
        .cloned()
    else {
        return Task::none();
    };
    let target = hit
        .and_then(|at| found.hits.get(at))
        .map(|hit| (hit.at, hit.kind));
    let open = app
        .panes
        .iter()
        .position(|pane| pane.agent_session.as_deref() == Some(found.id.as_str()));
    let state = &mut app.panel.timeline;
    state.all = false;
    state.filter = Filter::All;
    state.target = target;
    state.events.clear();
    state.read = None;
    state.loaded_at = None;
    state.match_at = 0;
    state.earlier = 0;
    state.past = None;
    match open {
        Some(index) => {
            state.session = None;
            super::update(app, Msg::Focus(index))
        }
        None => {
            state.past = Some(Past {
                id: found.id,
                title: found.title,
                agent: found.agent,
                folder: found.folder,
                path: found.path,
            });
            Task::none()
        }
    }
}

fn leave_past(app: &mut App) {
    let state = &mut app.panel.timeline;
    state.past = None;
    state.all = true;
    state.session = None;
    state.events.clear();
    state.read = None;
    state.loaded_at = None;
    state.earlier = 0;
}

/// Opens the changes of the session's folder on the edited file.
fn open_edit(app: &mut App, path: &str) -> Task<Msg> {
    let folder = match &app.panel.timeline.past {
        Some(past) => Some(past.folder.clone()),
        None => app
            .panes
            .get(app.focused)
            .and_then(|pane| pane.launch.as_ref())
            .map(|launch| launch.cwd.clone()),
    };
    let Some(folder) = folder.filter(|folder| !folder.is_empty()) else {
        return Task::none();
    };
    let local = |path: &str| dawsha_core::local_path::is_local(Path::new(path));
    if !local(&folder) || !local(path) {
        app.status = "Network and device paths are not used.".to_owned();
        return Task::none();
    }
    let file = relative_path(path, &folder);
    if Path::new(&file).has_root() || Path::new(&file).is_absolute() {
        app.status = "That file is outside this session's folder.".to_owned();
        return Task::none();
    }
    app.files.set_folder(Some(folder));
    app.layout = super::Layout::Files;
    super::panes::resize_all(app);
    let tick = super::files_tick(app);
    let shown = super::update(
        app,
        Msg::Files(crate::files_ui::FilesMsg::ShowChanges(file)),
    );
    Task::batch([tick, shown])
}

fn replay(app: &mut App) -> Task<Msg> {
    if let Some(note) =
        crate::recordings::unavailable_note(crate::recordings::link_records(app.link.as_ref()))
    {
        app.status = note.into();
        return Task::none();
    }
    let Some(pane) = app.panes.get(app.focused) else {
        return Task::none();
    };
    let session = pane.snapshot.session.0;
    let started = pane
        .launch
        .as_ref()
        .and_then(|launch| Some((i64::try_from(launch.started_at).ok()?, launch.cwd.clone())));
    let Some(entries) = app.panel.recordings.entries.as_ref() else {
        app.send(Message::ListRecordings);
        app.status = "The recordings are still being read. Press Replay again.".to_owned();
        return Task::none();
    };
    let found = started.and_then(|(at, cwd)| {
        crate::timeline_insights::matching_recording(entries, session, at, &cwd)
            .map(|entry| entry.id.clone())
    });
    match found {
        Some(id) => super::update(app, Msg::ReadRecording(id)),
        None => {
            app.status = if app.settings.record_sessions {
                "No recording can be matched to this session for certain.".to_owned()
            } else {
                "Recording is off, so there is no recording of this session.".to_owned()
            };
            Task::none()
        }
    }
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
    let title = match &app.panel.timeline.past {
        Some(past) => past.title.clone(),
        None => app
            .panes
            .get(app.focused)
            .map_or_else(String::new, |p| p.name.clone()),
    };
    let text = markdown(&title, &app.panel.timeline.shown());
    crate::work::perform(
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
            if state.past.is_some() || state.session == Some(session) {
                match events {
                    Ok(Some((mark, events))) => {
                        state.events = events;
                        state.read = Some(mark);
                        state.land_on_target();
                        return reveal_match(app);
                    }
                    Ok(None) => {}
                    Err(error) => app.status = error,
                }
            }
        }
        TimelineMsg::Filter(filter) => {
            app.panel.timeline.filter = filter;
            app.panel.timeline.first_match();
            if app.panel.timeline.all {
                return search(app, Duration::ZERO);
            }
            return reveal_match(app);
        }
        TimelineMsg::Search(text) => {
            app.panel.timeline.search = text;
            app.panel.timeline.first_match();
            if app.panel.timeline.all {
                return search(app, DEBOUNCE);
            }
            return reveal_match(app);
        }
        TimelineMsg::Scope(all) => {
            if app.panel.timeline.past.is_some() {
                leave_past(app);
            }
            let state = &mut app.panel.timeline;
            state.all = all;
            if all && state.filter == Filter::Approvals {
                state.filter = Filter::All;
            }
            state.first_match();
            return search(app, Duration::ZERO);
        }
        TimelineMsg::Step(forward) => {
            if app.panel.timeline.all {
                return search(app, Duration::ZERO);
            }
            let state = &mut app.panel.timeline;
            let count = search_events(&state.shown(), &state.search).len();
            let at = isize::try_from(state.match_at).unwrap_or(-1);
            state.match_at = step_match(count, at, forward).unwrap_or(0);
            return reveal_match(app);
        }
        TimelineMsg::Submit => {
            let forward = !app.modifiers.shift();
            return update(app, TimelineMsg::Step(forward));
        }
        TimelineMsg::Earlier => app.panel.timeline.earlier += 1,
        TimelineMsg::Insights => {
            app.panel.timeline.insights_closed = !app.panel.timeline.insights_closed;
        }
        TimelineMsg::AgentMenu(open) => app.panel.timeline.everywhere.agent_menu = open,
        TimelineMsg::Agent(agent) => {
            app.panel.timeline.everywhere.agent = agent;
            app.panel.timeline.everywhere.agent_menu = false;
            return search(app, Duration::ZERO);
        }
        TimelineMsg::ThisProject(only) => {
            app.panel.timeline.everywhere.this_project = only;
            return search(app, Duration::ZERO);
        }
        TimelineMsg::Found(generation, found) => {
            let everywhere = &mut app.panel.timeline.everywhere;
            if generation == everywhere.generation {
                everywhere.searching = false;
                everywhere.cancel = None;
                match found {
                    Ok(report) => everywhere.report = Some(report),
                    Err(error) => everywhere.error = Some(error),
                }
            }
        }
        TimelineMsg::OpenResult(group, hit) => {
            if !app.panel.timeline.everywhere.dialog {
                return open_result(app, group, hit);
            }
            app.panel.timeline.everywhere.dialog = false;
            let shown = if super::sessions::is_sessions(app.layout) {
                Task::none()
            } else {
                super::update(app, Msg::Sessions(super::sessions::SessionsMsg::Show))
            };
            let found = open_result(app, group, hit);
            return Task::batch([shown, found, update(app, TimelineMsg::Open)]);
        }
        TimelineMsg::Dialog(open) => {
            app.panel.timeline.everywhere.dialog = open;
            if !open {
                app.panel.timeline.all = false;
                return Task::none();
            }
            if app.panel.timeline.past.is_some() {
                leave_past(app);
            }
            app.panel.timeline.all = true;
            app.panel.timeline.filter = Filter::All;
            return Task::batch([
                search(app, Duration::ZERO),
                iced::widget::operation::focus(search_id()),
            ]);
        }
        TimelineMsg::LeavePast => leave_past(app),
        TimelineMsg::ResumePast => {
            if let Some(past) = &app.panel.timeline.past {
                let entry = super::resume::ResumeEntry {
                    folder: past.folder.clone(),
                    session: dawsha_agents::scan::Resumable {
                        agent: past.agent,
                        id: past.id.clone(),
                        title: past.title.clone(),
                        modified: std::time::SystemTime::now(),
                    },
                };
                return super::resume::resume(app, &entry);
            }
        }
        TimelineMsg::Edit(path) => return open_edit(app, &path),
        TimelineMsg::Replay => return replay(app),
        TimelineMsg::Export => return export(app),
        TimelineMsg::Exported(Ok(Some(path))) => app.status = format!("Exported to {path}"),
        TimelineMsg::Exported(Ok(None)) => {}
        TimelineMsg::Exported(Err(error)) => app.status = error,
    }
    Task::none()
}

pub fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("search-all-sessions")
}

/// The widget id of the current match's row.
pub fn match_id() -> iced::widget::Id {
    iced::widget::Id::new("timeline-match")
}

fn reveal_match(app: &App) -> Task<Msg> {
    if app.panel.timeline.search.trim().is_empty() {
        return Task::none();
    }
    let scroll = iced::widget::Id::new(crate::ui::SIDE_SCROLL);
    let reveal = crate::ui::reveal::Reveal::new(scroll.clone(), match_id());
    iced::advanced::widget::operate(reveal).then(move |y| {
        iced::widget::operation::scroll_to(
            scroll.clone(),
            iced::widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    })
}
