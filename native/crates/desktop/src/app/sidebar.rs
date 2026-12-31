//! The sidebar's state and messages: filtering, hovering, menus, projects and their folders. The
//! folders are checked off the window's thread.

use super::unseen_done::Unseen;
use super::{App, Msg};
use crate::frame::model::State;
use crate::frame::project::Sort;
use crate::panel::PanelTab;
use dawsha_status::rules::RuleState;
use iced::Task;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(super) use super::sidebar_actions::update;
pub use super::sidebar_data::{displayed, projects, sessions};

/// The id of the rename field, for focusing it.
pub const RENAME_ID: &str = "sidebar-rename";
/// How often the project folders are looked for.
const CHECK_EVERY: Duration = Duration::from_secs(10);
/// How often the sessions' states are timed.
const CLOCK_EVERY: Duration = Duration::from_millis(500);
const FINISHED_EVERY: Duration = Duration::from_secs(5);

/// An open menu, with the window height it opened at.
#[derive(Debug, Clone, PartialEq)]
pub enum Menu {
    /// Sort and filter the projects.
    Sort(f32),
    /// A project's actions.
    Project(String, f32),
    /// A session's actions, by its number.
    Session(u64, f32),
    /// The sessions of a project on the rail.
    Flyout(String, f32),
    /// A pane header's actions: the session, and where the menu's right edge and top are.
    Pane(u64, f32, f32),
    /// The accounts a new Claude session can start on: the launcher, and the project whose row asked.
    Start(usize, Option<String>),
}

impl Menu {
    /// Whether both menus belong to the same button, wherever it has scrolled to.
    pub fn same_target(&self, other: &Menu) -> bool {
        match (self, other) {
            (Menu::Sort(_), Menu::Sort(_)) => true,
            (Menu::Project(a, _), Menu::Project(b, _))
            | (Menu::Flyout(a, _), Menu::Flyout(b, _)) => a == b,
            (Menu::Session(a, _), Menu::Session(b, _)) => a == b,
            (Menu::Pane(a, ..), Menu::Pane(b, ..)) => a == b,
            (Menu::Start(..), Menu::Start(..)) => true,
            _ => false,
        }
    }
}

/// The row under the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hover {
    /// A project row.
    Project(String),
    /// A session row.
    Session(u64),
    /// A Finished group head.
    Finished(String),
}

/// How long a session has been doing what it does.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    /// What it is doing.
    pub state: State,
    /// Since when.
    pub since: Instant,
    /// The same moment in Unix seconds.
    pub at: u64,
}

/// What the sidebar holds while the window runs.
#[derive(Debug, Default)]
pub struct SidebarState {
    /// The text in "Find a session".
    pub filter: String,
    /// The open menu.
    pub menu: Option<Menu>,
    /// The row under the pointer.
    pub hover: Option<Hover>,
    /// Whether the pointer is anywhere over the open sidebar.
    pub over: bool,
    /// Sessions that belong in Finished.
    pub finished: HashSet<u64>,
    /// The person unfolded the list while the window was too narrow for it beside the Side panel.
    pub keep_open: bool,
    /// Quiet projects opened by the user; not kept between starts.
    pub open_quiet: HashSet<String>,
    /// The Sidebar frame shows its rail on Files until the person opens the sidebar there.
    pub files_expanded: bool,
    /// Folders the last check did not find.
    pub missing: HashSet<String>,
    /// How far the list is scrolled.
    pub scroll: f32,
    /// The project being renamed and the name typed so far.
    pub rename: Option<(String, String)>,
    /// The project waiting for the remove question.
    pub remove: Option<String>,
    /// Each session's state and when it began.
    pub clocks: HashMap<u64, Clock>,
    /// Finished sessions marked reviewed without being opened; the next look at the states takes them as seen.
    pub reviewed: HashSet<u64>,
    /// The finished, unseen sessions as saved, read on the first look.
    unseen: Option<Vec<Unseen>>,
    clock_due: Option<Instant>,
    finished_due: Option<Instant>,
    /// Renaming, noting and snoozing sessions.
    pub care: super::care::CareState,
    /// The project dialogs and the spending watch.
    pub project_care: super::project_care::ProjectCare,
    /// "Send to several…" and the messages still waiting.
    pub broadcast: super::broadcast::Broadcast,
    /// The row last pressed, to tell a double click.
    pub(super) pressed: Option<(u64, Instant)>,
    pub(super) check_due: Option<Instant>,
    pub(super) checking: bool,
}

/// A message of the sidebar.
#[derive(Debug, Clone)]
pub enum SidebarMsg {
    /// The pointer entered or left the sidebar.
    Pointer(bool),
    /// The find field changed.
    Filter(String),
    /// Show the sidebar and type in the find field.
    Find,
    /// The list scrolled.
    Scrolled(f32),
    /// The pointer entered a row.
    Enter(Hover),
    /// The pointer left a row.
    Leave(Hover),
    /// Open a menu, or close it when it is open.
    Menu(Menu),
    /// Close the menu or dialog.
    Cancel,
    /// Change the order of the projects.
    Sort(Sort),
    /// Leave out projects without sessions, or show them.
    HideEmpty(bool),
    /// Fold or open a project's sessions.
    Fold(String),
    /// Fold or open one project's Finished group.
    FinishedFold(String),
    /// Open or close a project of the "No sessions" group.
    Quiet(String),
    /// A pane header's Chat: focus the session and open its chat.
    PaneChat(u64),
    /// A pane header's restore button: back to the grid.
    Restore,
    /// Show only this session's pane.
    Maximize(u64),
    /// Show what a pane's chat used.
    PaneInventory(u64),
    /// Open the panel of this session on the facts of its project.
    PaneFacts(u64),
    /// The pane header's button: shows what the chat used, or closes the panel that shows it.
    ToggleInventory(u64),
    /// Fold the sidebar to the rail, or open it.
    Collapse,
    /// Open the side panel on this tab.
    ShowPanel(PanelTab),
    /// Show this session.
    Open(u64),
    /// Start a launcher in this project.
    Start(String, usize),
    /// List this project's saved sessions.
    Resume(String),
    /// Open this closed session again: its agent and id.
    ResumeOne(String, String),
    /// Open this project in Files.
    Files(String),
    /// Copy a session's name.
    Copy(String),
    /// Close a session, asking first.
    Close(u64),
    /// Pin or unpin a project.
    Pin(String, bool),
    /// Move a project one place, up when true.
    Move(String, bool),
    /// Open the rename dialog.
    Rename(String),
    /// The rename field changed.
    RenameText(String),
    /// Save the typed name.
    SaveRename,
    /// Ask to remove a project.
    Remove(String),
    /// Remove the asked project.
    ConfirmRemove,
    /// Pick the folder a project moved to.
    Locate(String),
    /// The folder picked for the project that had this folder.
    Located(String, String, Option<String>),
    /// Which of these folders exist.
    Checked(Vec<(String, bool)>),
    /// A session action.
    Care(super::care::CareMsg),
    /// "Send to several…".
    Broadcast(super::broadcast::BroadcastMsg),
    /// A project action.
    Project(super::project_care::ProjectMsg),
}

/// Times the sessions' states and looks for the project folders, each when due.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.sidebar.finished_due.is_none_or(|due| now >= due) {
        app.sidebar.finished_due = Some(now + FINISHED_EVERY);
        super::sidebar_finished::tick(app, now);
    }
    let mut waiting = Task::none();
    if app.sidebar.clock_due.is_none_or(|due| now >= due) {
        app.sidebar.clock_due = Some(now + CLOCK_EVERY);
        time_states(app, now);
        super::care::wake_due(app);
        waiting = Task::batch([super::broadcast::tick(app), super::day::tick(app)]);
    }
    let early = super::pages::cost::tell_tick(app, now);
    let spending = Task::batch([waiting, early, super::project_care::tick(app, now)]);
    let due = app.sidebar.check_due.is_none_or(|due| now >= due);
    if app.sidebar.checking || !due {
        return spending;
    }
    app.sidebar.check_due = Some(now + CHECK_EVERY);
    let folders: Vec<String> = projects(app)
        .into_iter()
        .map(|p| p.folder)
        .filter(|f| !f.is_empty())
        .collect();
    if folders.is_empty() {
        return spending;
    }
    app.sidebar.checking = true;
    let checked = crate::work::perform(
        async move {
            let check = move || {
                folders
                    .into_iter()
                    .map(|folder| {
                        let found = std::path::Path::new(&folder).is_dir();
                        (folder, found)
                    })
                    .collect()
            };
            // A check that could not run says nothing is missing.
            tokio::task::spawn_blocking(check)
                .await
                .unwrap_or_else(|_| Vec::new())
        },
        |found| Msg::Sidebar(SidebarMsg::Checked(found)),
    );
    Task::batch([spending, checked])
}

/// What a pane does, from its program and screen.
pub fn pane_state(pane: &crate::pane::Pane) -> State {
    if pane.exit.is_some() {
        return State::Exited;
    }
    match pane.activity {
        Some(RuleState::Blocked) => State::Needs,
        Some(RuleState::Working) => State::Working,
        _ => State::Idle,
    }
}

/// Takes a finished session as seen without opening it.
pub fn mark_seen(app: &mut App, session: u64) {
    if let Some(clock) = app.sidebar.clocks.get_mut(&session) {
        if clock.state == State::Done {
            clock.state = State::Idle;
            app.sidebar.reviewed.insert(session);
        }
    }
}

/// Keeps each session's state clock. A session that stops working while unseen is "Done" until it
/// is focused.
pub fn time_states(app: &mut App, now: Instant) {
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let folder = app.notification_folder.clone();
    let saved = app.sidebar.unseen.take().unwrap_or_else(|| {
        folder
            .as_deref()
            .map(super::unseen_done::load)
            .unwrap_or_default()
    });
    let mut kept = saved.clone();
    let reviewed = std::mem::take(&mut app.sidebar.reviewed);
    let mut next = HashMap::with_capacity(app.panes.len());
    for (i, pane) in app.panes.iter().enumerate() {
        let id = pane.snapshot.session.0;
        let seen = app.watched() == Some(i) || reviewed.contains(&id);
        let old = app.sidebar.clocks.get(&id).copied();
        let mut state = pane_state(pane);
        let started = pane.launch.as_ref().map(|launch| launch.started_at);
        let before = saved
            .iter()
            .find(|unseen| unseen.session == id && Some(unseen.started) == started);
        if state == State::Idle
            && !seen
            && (before.is_some()
                || old.is_some_and(|c| matches!(c.state, State::Working | State::Done)))
        {
            state = State::Done;
        }
        let clock = match old {
            Some(clock) if clock.state == state => clock,
            old => Clock {
                state,
                since: now,
                at: match (old, pane.launch.as_ref()) {
                    _ if state == State::Done && before.is_some() => {
                        before.map_or(unix, |unseen| unseen.since)
                    }
                    (None, Some(launch)) => launch.started_at / 1000,
                    _ => unix,
                },
            },
        };
        if let Some(started) = started {
            kept.retain(|unseen| unseen.session != id);
            if clock.state == State::Done {
                kept.insert(
                    0,
                    Unseen {
                        session: id,
                        started,
                        since: clock.at,
                    },
                );
            }
        }
        next.insert(id, clock);
    }
    app.sidebar.clocks = next;
    kept.sort_by_key(|unseen| std::cmp::Reverse((unseen.since, unseen.session)));
    if let Some(folder) = folder.filter(|_| kept != saved) {
        if let Err(error) = super::unseen_done::save(&folder, &kept) {
            app.status = format!("Could not keep the finished sessions: {error}");
        }
    }
    app.sidebar.unseen = Some(kept);
}
