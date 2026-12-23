//! Brings the panes of the last run back once the supervisor has said what it still holds, and keeps
//! their list on disk. Only a launcher and its own resume words are started, never a saved command,
//! and nothing is typed into any pane.

use super::launch::spawn_request;
use super::panes::resize_all;
use super::{position, sessions, App, Layout, Msg, LAUNCHERS};
use crate::pane::{name_panes, Pane};
use crate::restore::{self, Live, Loaded, Saved, SavedPane, FAILURES_MAX};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_http::agent::AgentAccess;
use iced::Task;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Request ids of restored panes: drawers own `1 << 61` to `1 << 62` and scheduled starts the ids above.
const REQUESTS: u64 = 1 << 60;
const REQUESTS_END: u64 = 1 << 61;
/// How long restored agents wait for the settings that attach Dawsha's tools to them.
const TOOLS_WAIT: Duration = Duration::from_secs(5);
/// Session ids of panes that have no program; the supervisor never gets this far.
const PLACEHOLDER_BASE: u64 = 1 << 62;
const SAVE_EVERY: Duration = Duration::from_millis(500);
/// A restore that the window outlives by this long has not failed.
const SETTLED_AFTER: Duration = Duration::from_secs(15);
/// Numbers for grid places that cannot collide with those of the panes on screen.
const MOVED: usize = 500;
const WAITING: usize = 1000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    /// Nothing is left to restore.
    #[default]
    Done,
    /// The supervisor has not yet said what it holds.
    Waiting,
    /// The saved folders are being looked at.
    Checking,
    /// The programs are being started.
    Starting,
}

#[derive(Debug, Default)]
pub struct State {
    file: Option<PathBuf>,
    pub phase: Phase,
    saved: Saved,
    /// Panes waiting for the supervisor's answer, by request id, with their saved place.
    asked: HashMap<u64, (usize, SavedPane)>,
    /// Sessions the supervisor started whose pane has not arrived yet.
    arriving: HashMap<SessionId, (usize, SavedPane)>,
    /// The saved place of each restored pane.
    places: HashMap<SessionId, usize>,
    /// The pane each saved grid place has become.
    boxes: HashMap<usize, SessionId>,
    /// Panes that could not be started or were not restored; they stay in the file.
    held: Vec<SavedPane>,
    /// The notice that restoring was skipped is showing.
    pub skipped: bool,
    requests: u64,
    placeholders: u64,
    failures: u32,
    failed: bool,
    settles_at: Option<Instant>,
    save_at: Option<Instant>,
    written: String,
    /// Set once preparing the Mission and HTTP tools has succeeded or failed.
    pub mcp_settled: bool,
    pub http_settled: bool,
    /// Looked-at folders waiting for the tool settings, and until when.
    ready_to_start: Option<(Vec<Checked>, Instant)>,
}

/// A saved pane, its place, and the folder it can start in.
type Checked = (usize, SavedPane, Option<String>);

#[derive(Debug, Clone)]
pub enum RestoreMsg {
    Checked(Vec<Checked>),
    RestoreSkipped,
    DismissSkipped,
    Choose(u64),
    Chosen(u64, Option<String>),
    FolderChecked(String, Option<String>),
}

fn send(message: RestoreMsg) -> Msg {
    Msg::Restore(message)
}

/// Reads the saved panes. Until the supervisor has answered, the file is not written.
pub fn load(app: &mut App, file: PathBuf) {
    let saved = match restore::load(&file) {
        Loaded::Saved(saved) => saved,
        Loaded::Nothing => Saved::default(),
        Loaded::SetAside(kept) => {
            app.status = format!(
                "The list of open panes could not be read. It is kept as {}.",
                kept.display()
            );
            Saved::default()
        }
        Loaded::Unreadable(error) => {
            app.status = format!("The list of open panes could not be read: {error}");
            return;
        }
    };
    app.restore.file = Some(file);
    app.restore.failures = saved.failures;
    app.restore.phase = if saved.panes.is_empty() {
        Phase::Done
    } else {
        Phase::Waiting
    };
    app.restore.saved = saved;
}

fn folder_of(pane: &Pane) -> String {
    pane.missing
        .clone()
        .or_else(|| {
            pane.launch
                .as_ref()
                .map(|launch| launch.cwd.clone())
                .filter(|cwd| !cwd.is_empty())
        })
        .or_else(|| pane.folder.clone())
        .unwrap_or_default()
}

fn started_as(pane: &Pane) -> Option<(u64, u64)> {
    pane.launch
        .as_ref()
        .map(|launch| (pane.snapshot.session.0, launch.started_at))
}

fn live(app: &App) -> Vec<Live> {
    app.panes
        .iter()
        .filter(|pane| pane.missing.is_none())
        .map(|pane| Live {
            kind: pane.kind,
            folder: folder_of(pane),
            session: started_as(pane),
            conversation: pane.agent_session.clone(),
            command: app
                .commands
                .get(&pane.snapshot.session)
                .cloned()
                .unwrap_or_default(),
        })
        .collect()
}

/// The supervisor has sent everything it holds; `full_answer` is false for one too old to say so.
pub(super) fn answered(app: &mut App, full_answer: bool) -> Task<Msg> {
    if app.restore.phase != Phase::Waiting {
        return Task::none();
    }
    if !full_answer {
        app.restore.phase = Phase::Done;
        return Task::none();
    }
    super::drawer::adopt(app, &app.restore.saved.drawers.clone());
    let panes = app.restore.saved.panes.clone();
    let held = restore::running(&panes, &live(app));
    for (place, (pane, _)) in panes
        .iter()
        .zip(&held)
        .enumerate()
        .filter(|(_, (_, held))| **held)
    {
        if let Some((id, _)) = pane.session {
            app.restore.places.insert(SessionId(id), place);
        }
        let open = app
            .panes
            .iter()
            .find(|each| {
                pane.session.is_some() && started_as(each) == pane.session
                    || pane.conversation.is_some() && each.agent_session == pane.conversation
            })
            .map(|each| each.snapshot.session);
        if let Some(open) = open {
            app.restore.places.insert(open, place);
            // An agent that says nothing for a while cannot be matched to its log again, so what was known is kept.
            if let Some(at) = position(app, open) {
                let known = &mut app.panes[at].agent_session;
                if known.is_none() {
                    known.clone_from(&pane.conversation);
                }
            }
            join(app, open, pane.tab);
            reopen_chat(app, open, pane.chat.then_some(pane.kind));
        }
    }
    let wanted: Vec<(usize, SavedPane)> = panes
        .into_iter()
        .enumerate()
        .filter(|(place, _)| !held[*place])
        .collect();
    if wanted.is_empty() {
        finish(app);
        return Task::none();
    }
    if app.restore.failures >= FAILURES_MAX {
        app.restore.held = wanted.into_iter().map(|(_, pane)| pane).collect();
        app.restore.skipped = true;
        app.restore.failures = 0;
        app.restore.phase = Phase::Done;
        write(app);
        return Task::none();
    }
    begin(app, wanted)
}

/// Counts the attempt on disk before anything starts, then looks at the folders off the window's thread.
fn begin(app: &mut App, wanted: Vec<(usize, SavedPane)>) -> Task<Msg> {
    app.restore.failures = app.restore.failures.saturating_add(1);
    app.restore.failed = false;
    app.restore.saved.failures = app.restore.failures;
    let text = restore::encode(&app.restore.saved);
    write_text(app, text);
    app.restore.phase = Phase::Checking;
    crate::work::perform(
        async move {
            wanted
                .into_iter()
                .map(|(place, pane)| {
                    let folder = restore::usable_folder(&pane.folder);
                    (place, pane, folder)
                })
                .collect()
        },
        |checked| send(RestoreMsg::Checked(checked)),
    )
}

fn tools_ready(app: &App) -> bool {
    (!app.settings.mission_agent_access || app.restore.mcp_settled)
        && (app.settings.http.access == AgentAccess::Off || app.restore.http_settled)
        && (!(app.settings.session_tools.plan || app.settings.session_tools.checks)
            || app.session_tools.settled)
}

/// Starts the waiting panes once the tools are settled, or without them after a few seconds, so they
/// get the same arguments as a session started by hand.
fn start_when_ready(app: &mut App, now: Instant) -> Task<Msg> {
    let ready = tools_ready(app);
    let Some((checked, _)) = app
        .restore
        .ready_to_start
        .take_if(|(_, until)| ready || now >= *until)
    else {
        return Task::none();
    };
    if !ready {
        app.status =
            "Dawsha's agent tools were not ready, so the restored sessions started without them."
                .to_string();
    }
    start(app, checked);
    view_task(app)
}

fn start(app: &mut App, checked: Vec<Checked>) {
    app.restore.phase = Phase::Starting;
    let wanted: Vec<SavedPane> = checked.iter().map(|(_, pane, _)| pane.clone()).collect();
    let open = live(app);
    let held = restore::running(&wanted, &open);
    let arguments = restore::arguments(&wanted, &open);
    for (((place, pane, folder), held), args) in checked.into_iter().zip(held).zip(arguments) {
        if held {
            continue;
        }
        match folder {
            Some(folder) => spawn(app, place, pane, folder, args),
            None if app.settings.agent_status.keep_missing_folders => {
                placeholder(app, place, pane);
            }
            None => {}
        }
    }
    finish_when_arrived(app);
}

fn spawn(app: &mut App, place: usize, pane: SavedPane, folder: String, args: Vec<String>) {
    app.restore.requests += 1;
    let request = REQUESTS + app.restore.requests;
    if request >= REQUESTS_END {
        app.restore.held.push(pane);
        return;
    }
    let started = LAUNCHERS
        .iter()
        .position(|(kind, _, _)| *kind == pane.kind)
        .and_then(|index| spawn_request(app, index, args, folder, Some(request)));
    match started {
        Some(_) => {
            app.restore.asked.insert(request, (place, pane));
        }
        None => app.restore.held.push(pane),
    }
}

/// A pane that keeps its place while its folder is gone.
fn placeholder(app: &mut App, place: usize, saved: SavedPane) {
    let session = SessionId(PLACEHOLDER_BASE + app.restore.placeholders);
    app.restore.placeholders += 1;
    let snapshot = Snapshot {
        session,
        generation: 0,
        seq: 0,
        cols: 80,
        rows: 24,
        lines: Vec::new(),
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    let mut pane = Pane::new(snapshot, saved.kind);
    pane.exit = Some(None);
    pane.missing = Some(saved.folder.clone());
    let tab = saved.tab;
    let chat = saved.chat.then_some(saved.kind);
    give(&mut pane, saved);
    // A network folder is named in the notice and nowhere else, so nothing else opens it.
    pane.folder = pane
        .folder
        .filter(|folder| dawsha_core::local_path::is_local(std::path::Path::new(folder)));
    app.panes.push(pane);
    app.restore.places.insert(session, place);
    join(app, session, tab);
    name_panes(&mut app.panes);
    resize_all(app);
    reopen_chat(app, session, chat);
}

/// A pane that showed its chat shows it again.
fn reopen_chat(app: &mut App, session: SessionId, kind: Option<crate::pane::Kind>) {
    let Some(kind) = kind.filter(|kind| kind.agent().is_some()) else {
        return;
    };
    let chat = app.chat.ensure(session);
    chat.start(session, kind);
    chat.shown = true;
}

fn give(pane: &mut Pane, saved: SavedPane) {
    pane.folder = Some(saved.folder);
    pane.agent_session = saved.conversation;
    pane.mine.name = saved.name;
    pane.mine.tag = saved.tag.as_deref().and_then(crate::care::Tag::from_id);
    pane.mine.starred = saved.starred;
}

/// Makes a restored pane a tab beside the others of its saved place. Session ids are new after the
/// background service restarts, so the saved place is what ties them.
fn join(app: &mut App, session: SessionId, tab: Option<(usize, bool)>) {
    let (Some((at, front)), Some(i)) = (tab, position(app, session)) else {
        return;
    };
    let own = super::tabs::group_of(&app.panes[i]);
    let group = *app.restore.boxes.entry(at).or_insert(own);
    super::tabs::adopt(app, i, group, front);
}

/// Whether a restore is about to start this conversation.
pub(super) fn coming(app: &App, conversation: &str) -> bool {
    let restore = &app.restore;
    restore
        .asked
        .values()
        .chain(restore.arriving.values())
        .map(|(_, pane)| pane)
        .chain(
            restore
                .ready_to_start
                .iter()
                .flat_map(|(checked, _)| checked.iter().map(|(_, pane, _)| pane)),
        )
        .any(|pane| pane.conversation.as_deref() == Some(conversation))
}

/// The supervisor's answer to one restored start; false when the request was someone else's.
pub(super) fn spawned(app: &mut App, request: u64, session: Option<SessionId>) -> bool {
    if !(REQUESTS..REQUESTS_END).contains(&request) {
        return false;
    }
    let Some((place, pane)) = app.restore.asked.remove(&request) else {
        return false;
    };
    match session {
        Some(session) => {
            app.restore.arriving.insert(session, (place, pane));
        }
        None => {
            app.restore.failed = true;
            app.restore.held.push(pane);
            finish_when_arrived(app);
        }
    }
    true
}

/// A new pane arrived: a restored one gets back what was saved for it.
pub(super) fn appeared(app: &mut App, session: SessionId) {
    let Some((place, saved)) = app.restore.arriving.remove(&session) else {
        return;
    };
    if let Some(i) = position(app, session) {
        let tab = saved.tab;
        let chat = saved.chat.then_some(saved.kind);
        give(&mut app.panes[i], saved);
        reopen_chat(app, session, chat);
        app.restore.places.insert(session, place);
        join(app, session, tab);
        name_panes(&mut app.panes);
    }
    finish_when_arrived(app);
}

fn finish_when_arrived(app: &mut App) {
    if app.restore.phase == Phase::Starting
        && app.restore.asked.is_empty()
        && app.restore.arriving.is_empty()
    {
        finish(app);
    }
}

/// Puts the panes back in their order, with the saved focus and maximised or chat view.
fn finish(app: &mut App) {
    app.restore.phase = Phase::Done;
    let places = std::mem::take(&mut app.restore.places);
    app.panes.sort_by_key(|pane| {
        places
            .get(&pane.snapshot.session)
            .copied()
            .unwrap_or(usize::MAX)
    });
    super::tabs::gather(app);
    if let Some(focus) = app
        .panes
        .iter()
        .position(|pane| places.get(&pane.snapshot.session) == Some(&app.restore.saved.focus))
    {
        app.focused = focus;
    }
    name_panes(&mut app.panes);
    resize_all(app);
    if !app.restore.failed {
        app.restore.settles_at = Some(Instant::now() + SETTLED_AFTER);
    }
}

fn view_task(app: &App) -> Task<Msg> {
    if !sessions::is_sessions(app.layout) || app.panes.is_empty() {
        return Task::none();
    }
    match app.restore.saved.view.as_deref() {
        Some("focus") => Task::done(Msg::SetLayout(Layout::Focus)),
        Some("chat") => Task::done(Msg::SetLayout(Layout::Focus))
            .chain(Task::done(Msg::SetLayout(Layout::Chat))),
        _ => Task::none(),
    }
}

fn current(app: &App) -> Saved {
    let mut groups: Vec<SessionId> = Vec::new();
    let mut panes: Vec<SavedPane> = app
        .panes
        .iter()
        .map(|pane| {
            let group = super::tabs::group_of(pane);
            let at = groups.iter().position(|g| *g == group).unwrap_or_else(|| {
                groups.push(group);
                groups.len() - 1
            });
            SavedPane {
                kind: pane.kind,
                folder: folder_of(pane),
                session: started_as(pane),
                conversation: pane.agent_session.clone(),
                name: pane.mine.name.clone(),
                tag: pane.mine.tag.map(|tag| tag.id().to_string()),
                starred: pane.mine.starred,
                tab: Some((at, !pane.behind)),
                chat: app.chat.shown(pane.snapshot.session),
            }
        })
        .collect();
    // A pane not on screen yet keeps its place beside the tabs that already are.
    let placed = |pane: &SavedPane| {
        let mut pane = pane.clone();
        pane.tab = pane.tab.map(|(at, front)| {
            let shown = app.restore.boxes.get(&at);
            let shown = shown.and_then(|group| groups.iter().position(|g| g == group));
            (shown.unwrap_or(WAITING + at), front)
        });
        pane
    };
    let mut coming: Vec<&(usize, SavedPane)> = app
        .restore
        .asked
        .values()
        .chain(app.restore.arriving.values())
        .collect();
    coming.sort_by_key(|(place, _)| *place);
    panes.extend(coming.into_iter().map(|(_, pane)| placed(pane)));
    panes.extend(app.restore.held.iter().map(placed));
    Saved {
        panes,
        focus: app.focused,
        view: match app.layout {
            Layout::Focus => Some("focus".to_string()),
            _ => None,
        },
        failures: app.restore.failures,
        drawers: super::drawer::remembered(app),
    }
}

fn write_text(app: &mut App, text: String) {
    let Some(file) = app.restore.file.as_ref() else {
        return;
    };
    if text == app.restore.written {
        return;
    }
    match dawsha_store::write_atomic(file, text.as_bytes()) {
        Ok(()) => app.restore.written = text,
        Err(error) => app.status = format!("Could not save the list of open panes: {error}"),
    }
}

/// Writes the list now, unless the saved one has not been restored yet.
pub(super) fn write(app: &mut App) {
    if matches!(app.restore.phase, Phase::Waiting | Phase::Checking) {
        return;
    }
    let text = restore::encode(&current(app));
    write_text(app, text);
}

/// The window is closing: a restore that started every program has not failed.
pub(super) fn flush(app: &mut App) {
    if app.restore.phase == Phase::Done && !app.restore.failed {
        app.restore.failures = 0;
    }
    write(app);
}

/// Whether `message` is meant for a pane that has no program; the supervisor must never see it.
pub(super) fn for_placeholder(message: &Message) -> bool {
    match message {
        Message::Input { session, .. }
        | Message::PasteText { session, .. }
        | Message::Resize { session, .. }
        | Message::Kill { session }
        | Message::Scroll { session, .. }
        | Message::ReadHistory { session, .. }
        | Message::ReadTail { session, .. }
        | Message::SetRecordingPaused { session, .. }
        | Message::SetRecordingTitle { session, .. } => is_placeholder(*session),
        _ => false,
    }
}

pub(super) fn is_placeholder(session: SessionId) -> bool {
    session.0 >= PLACEHOLDER_BASE
}

/// Starts what waits for the tools, and saves a change shortly after it happens.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let started = start_when_ready(app, now);
    save_due(app, now);
    started
}

fn save_due(app: &mut App, now: Instant) {
    if app.restore.file.is_none() || app.restore.save_at.is_some_and(|at| now < at) {
        return;
    }
    app.restore.save_at = Some(now + SAVE_EVERY);
    if app.restore.settles_at.is_some_and(|at| now >= at) {
        app.restore.settles_at = None;
        app.restore.failures = 0;
    }
    write(app);
}

fn relocate(app: &mut App, old: String, folder: String) {
    let mut replaced: Vec<(SessionId, usize, SavedPane)> = app
        .panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.missing.as_ref() == Some(&old))
        .map(|(place, pane)| {
            let saved = SavedPane {
                kind: pane.kind,
                folder: folder.clone(),
                session: None,
                conversation: pane.agent_session.clone(),
                name: pane.mine.name.clone(),
                tag: pane.mine.tag.map(|tag| tag.id().to_string()),
                starred: pane.mine.starred,
                tab: None,
                chat: app.chat.shown(pane.snapshot.session),
            };
            (pane.snapshot.session, place, saved)
        })
        .collect();
    if replaced.is_empty() {
        return;
    }
    // Tabs whose pane stays on screen go back to it.
    for (session, _, saved) in &mut replaced {
        let Some(i) = position(app, *session) else {
            continue;
        };
        let group = super::tabs::group_of(&app.panes[i]);
        let at = MOVED + super::tabs::members(app, group)[0];
        app.restore.boxes.insert(at, group);
        saved.tab = Some((at, !app.panes[i].behind));
    }
    app.restore.places = app
        .panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.missing.as_ref() != Some(&old))
        .map(|(at, pane)| (pane.snapshot.session, at))
        .collect();
    app.restore.saved.focus = app.focused;
    app.restore.saved.view = None;
    app.panes.retain(|pane| pane.missing.as_ref() != Some(&old));
    app.focused = app.focused.min(app.panes.len().saturating_sub(1));
    super::change_settings(app, |settings| {
        for project in &mut settings.sidebar.projects {
            if crate::recent::same(&project.folder, &old) {
                project.folder = folder.clone();
            }
        }
        for recent in &mut settings.recent_folders {
            if crate::recent::same(recent, &old) {
                *recent = folder.clone();
            }
        }
    });
    let wanted: Vec<SavedPane> = replaced.iter().map(|(_, _, pane)| pane.clone()).collect();
    let arguments = restore::arguments(&wanted, &live(app));
    app.restore.phase = Phase::Starting;
    for ((_, place, pane), args) in replaced.into_iter().zip(arguments) {
        spawn(app, place, pane, folder.clone(), args);
    }
    name_panes(&mut app.panes);
    resize_all(app);
    finish_when_arrived(app);
}

pub(super) fn update(app: &mut App, message: RestoreMsg) -> Task<Msg> {
    match message {
        RestoreMsg::Checked(checked) => {
            if app.restore.phase == Phase::Checking {
                let now = Instant::now();
                app.restore.ready_to_start = Some((checked, now + TOOLS_WAIT));
                return start_when_ready(app, now);
            }
        }
        RestoreMsg::RestoreSkipped => {
            if app.restore.phase == Phase::Done && app.restore.skipped {
                app.restore.skipped = false;
                app.restore.places = app
                    .panes
                    .iter()
                    .enumerate()
                    .map(|(at, pane)| (pane.snapshot.session, at))
                    .collect();
                let after = app.panes.len();
                let held = std::mem::take(&mut app.restore.held);
                let open = restore::running(&held, &live(app));
                let wanted: Vec<(usize, SavedPane)> = held
                    .into_iter()
                    .zip(open)
                    .filter(|(_, running)| !running)
                    .map(|(pane, _)| pane)
                    .enumerate()
                    .map(|(at, pane)| (after + at, pane))
                    .collect();
                app.restore.saved = current(app);
                app.restore
                    .saved
                    .panes
                    .extend(wanted.iter().map(|(_, pane)| pane.clone()));
                return begin(app, wanted);
            }
        }
        RestoreMsg::DismissSkipped => app.restore.skipped = false,
        RestoreMsg::Choose(session) => {
            let dialog = rfd::AsyncFileDialog::new().set_title("Choose folder");
            return crate::work::perform(dialog.pick_folder(), move |picked| {
                let folder = picked.map(|handle| handle.path().to_string_lossy().into_owned());
                send(RestoreMsg::Chosen(session, folder))
            });
        }
        RestoreMsg::Chosen(session, Some(folder)) => {
            let Some(old) =
                position(app, SessionId(session)).and_then(|i| app.panes[i].missing.clone())
            else {
                return Task::none();
            };
            return crate::work::perform(
                async move { restore::usable_folder(&folder) },
                move |folder| send(RestoreMsg::FolderChecked(old.clone(), folder)),
            );
        }
        RestoreMsg::Chosen(_, None) => {}
        RestoreMsg::FolderChecked(old, Some(folder))
            if !folder.is_empty() && app.restore.phase == Phase::Done =>
        {
            relocate(app, old, folder);
        }
        RestoreMsg::FolderChecked(..) => {
            app.status =
                "Choose a folder on this computer. Network folders are not opened.".to_string();
        }
    }
    Task::none()
}
