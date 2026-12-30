//! Brings the panes of the last run back once the supervisor has said what it still holds, and keeps
//! their list on disk. Only a launcher and its own resume words are started, never a saved command,
//! and nothing is typed into any pane.

mod list;
#[cfg(test)]
mod tests;

use super::launch::spawn_capped;
use super::panes::resize_all;
use super::{position, sessions, App, Layout, Msg, LAUNCHERS};
use crate::pane::{name_panes, Pane};
use crate::restore::{self, Live, Loaded, Saved, SavedPane, FAILURES_MAX};
use crate::worktree_setup::Account;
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
    /// Panes to start once their folders were looked at and the tools are ready.
    wanted: Vec<(usize, SavedPane)>,
    /// Panes waiting for the supervisor's answer, by request id, with their saved place.
    asked: HashMap<u64, (usize, SavedPane)>,
    /// Sessions the supervisor started whose pane has not arrived yet.
    arriving: HashMap<SessionId, (usize, SavedPane)>,
    /// The saved place of each restored pane.
    places: HashMap<SessionId, usize>,
    /// The pane each saved grid place has become.
    boxes: HashMap<usize, SessionId>,
    /// Panes that could not be started or were not restored; they stay in the file at their place.
    held: Vec<(usize, SavedPane)>,
    /// What a pane without a program was saved as running.
    origin: HashMap<SessionId, (u64, u64)>,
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
/// A saved pane with its place, its folder when it can be used, and whether its conversation was never used.
type Checked = (usize, SavedPane, Option<String>, bool);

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
    // Before any pane arrives, so a save made while restoring says the same view.
    let maximised = matches!(saved.view.as_deref(), Some("focus" | "chat"));
    if maximised && !saved.panes.is_empty() && sessions::is_sessions(app.layout) {
        app.layout = Layout::Focus;
    }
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

/// The panes with a program, in the order [`live`] describes them.
fn running_sessions(app: &App) -> Vec<SessionId> {
    app.panes
        .iter()
        .filter(|pane| pane.missing.is_none())
        .map(|pane| pane.snapshot.session)
        .collect()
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
        // What an older supervisor holds may be only part of it, so the saved list is left alone.
        release(app);
        app.restore.phase = Phase::Done;
        return Task::none();
    }
    super::drawer::adopt(app, &app.restore.saved.drawers.clone());
    let panes = app.restore.saved.panes.clone();
    let open = running_sessions(app);
    let held = restore::matched(&panes, &live(app), true);
    let mut wanted = Vec::new();
    for (place, (pane, at)) in panes.into_iter().zip(held).enumerate() {
        match at {
            Some(at) => keep_running(app, open[at], place, &pane),
            None if pane.of_run => {}
            None => wanted.push((place, pane)),
        }
    }
    if wanted.is_empty() {
        finish(app);
        return Task::none();
    }
    if app.restore.failures >= FAILURES_MAX {
        app.restore.held = wanted;
        app.restore.skipped = true;
        app.restore.failures = 0;
        finish(app);
        app.restore.settles_at = None;
        write(app);
        return Task::none();
    }
    begin(app, wanted)
}

/// A saved pane that is still running takes back its place and what the window alone knew of it.
fn keep_running(app: &mut App, session: SessionId, place: usize, saved: &SavedPane) {
    app.restore.places.insert(session, place);
    let Some(i) = position(app, session) else {
        return;
    };
    let pane = &mut app.panes[i];
    // What was found on disk just now gives way to the project the pane was launched in.
    pane.place = saved.place.clone().or_else(|| pane.place.take());
    // An agent that says nothing for a while cannot be matched to its log again, so what was known is kept.
    if pane.agent_session.is_none() {
        pane.agent_session.clone_from(&saved.conversation);
    }
    // A shell reports the folder it moved to only as it moves.
    if pane.kind == crate::pane::Kind::Shell && !saved.folder.is_empty() {
        if let Some(launch) = pane.launch.as_mut() {
            launch.cwd.clone_from(&saved.folder);
        }
    }
    pane.handed |= saved.handed;
    pane.capped |= saved.capped;
    if let Some(rank) = saved.rank {
        pane.rank = SessionId(rank.into());
    }
    if let Some(before) = saved.session {
        super::care::carry_over(app, i, before);
    }
    let mine = &mut app.panes[i].mine;
    mine.name = mine.name.take().or_else(|| saved.name.clone());
    mine.tag = mine
        .tag
        .or_else(|| saved.tag.as_deref().and_then(crate::care::Tag::from_id));
    mine.starred |= saved.starred;
    join(app, session, saved.tab);
    reopen_chat(app, session, saved.chat.then_some(saved.kind));
}

/// The window no longer writes the list: another one, or an older supervisor, has the sessions.
pub(super) fn release(app: &mut App) {
    app.restore.file = None;
}

/// Counts the attempt on disk before anything starts, then looks at the folders off the window's thread.
fn begin(app: &mut App, wanted: Vec<(usize, SavedPane)>) -> Task<Msg> {
    app.restore.failures = app.restore.failures.saturating_add(1);
    app.restore.failed = false;
    app.restore.phase = Phase::Checking;
    app.restore.wanted.clone_from(&wanted);
    write(app);
    let homes = app.locations.sessions.clone();
    crate::work::perform(
        async move {
            wanted
                .into_iter()
                .map(|(place, pane)| {
                    let folder = restore::usable_folder(&pane.folder);
                    let unused = homes
                        .as_ref()
                        .is_some_and(|homes| restore::never_used(&pane, &homes.claude_projects));
                    (place, pane, folder, unused)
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
    Task::none()
}

fn start(app: &mut App, checked: Vec<Checked>) {
    app.restore.phase = Phase::Starting;
    app.restore.wanted.clear();
    let wanted: Vec<SavedPane> = checked.iter().map(|(_, pane, ..)| pane.clone()).collect();
    let open = live(app);
    let sessions = running_sessions(app);
    // A session opened while this waited is not one of the saved ones unless it resumed it.
    let held = restore::matched(&wanted, &open, false);
    let arguments = restore::arguments(&wanted, &open);
    for (((place, mut pane, folder, unused), held), mut args) in
        checked.into_iter().zip(held).zip(arguments)
    {
        if let Some(at) = held {
            keep_running(app, sessions[at], place, &pane);
            continue;
        }
        if unused {
            pane.conversation = None;
            args.clear();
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
        app.restore.held.push((place, pane));
        return;
    }
    app.knowledge.restoring = pane.place.clone();
    let started = LAUNCHERS
        .iter()
        .position(|(kind, _, _)| *kind == pane.kind)
        .and_then(|index| {
            let capped = pane.handed || pane.capped;
            let account = Account::Same(pane.account.clone());
            spawn_capped(app, index, args, folder, Some(request), capped, account)
        });
    // A launch that never reached its arguments must not leave the project to the next one.
    app.knowledge.restoring = None;
    match started {
        Some(_) => {
            app.restore.asked.insert(request, (place, pane));
        }
        None => app.restore.held.push((place, pane)),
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
    pane.account.clone_from(&saved.account);
    let tab = saved.tab;
    let chat = saved.chat.then_some(saved.kind);
    let before = saved.session;
    app.panes.push(pane);
    if let Some(before) = before {
        app.restore.origin.insert(session, before);
        super::care::carry_over(app, app.panes.len() - 1, before);
    }
    let Some(pane) = app.panes.last_mut() else {
        return;
    };
    give(pane, saved);
    // A network folder is named in the notice and nowhere else, so nothing else opens it.
    pane.folder = pane
        .folder
        .take()
        .filter(|folder| dawsha_core::local_path::is_local(std::path::Path::new(folder)));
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
    pane.place = saved.place.or_else(|| pane.place.take());
    pane.mine.name = saved.name;
    pane.mine.tag = saved.tag.as_deref().and_then(crate::care::Tag::from_id);
    pane.mine.starred = saved.starred;
    pane.handed = saved.handed;
    // It was started with this, in `spawn`, or will be.
    pane.capped = saved.handed || saved.capped;
    if let Some(rank) = saved.rank {
        pane.rank = SessionId(rank.into());
    }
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
        .chain(&restore.wanted)
        .any(|(_, pane)| pane.conversation.as_deref() == Some(conversation))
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
            app.restore.held.push((place, pane));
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
        if let Some(before) = saved.session {
            super::care::carry_over(app, i, before);
        }
        give(&mut app.panes[i], saved);
        if app.panes[i].mine != Default::default() {
            super::care::persist(app, i);
        }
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
    let at_place = |place: usize| {
        app.panes
            .iter()
            .position(|pane| places.get(&pane.snapshot.session) == Some(&place))
    };
    let focus = at_place(app.restore.saved.focus);
    let large = app.restore.saved.large.and_then(at_place);
    if let Some(focus) = focus {
        app.focused = focus;
    }
    if let Some(large) = large {
        app.sessions.large = Some(app.panes[large].snapshot.session.0);
    }
    name_panes(&mut app.panes);
    resize_all(app);
    if !app.restore.failed {
        app.restore.settles_at = Some(Instant::now() + SETTLED_AFTER);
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
    if app.restore.phase == Phase::Waiting {
        return;
    }
    let text = restore::encode(&list::current(app));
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
    let large = app.sessions.large.map(SessionId);
    app.restore.saved.large = large.and_then(|session| position(app, session));
    let mut replaced: Vec<(SessionId, usize, SavedPane)> = app
        .panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.missing.as_ref() == Some(&old))
        .map(|(place, pane)| {
            let saved = SavedPane {
                kind: pane.kind,
                folder: folder.clone(),
                session: app.restore.origin.get(&pane.snapshot.session).copied(),
                conversation: pane.agent_session.clone(),
                name: pane.mine.name.clone(),
                tag: pane.mine.tag.map(|tag| tag.id().to_string()),
                starred: pane.mine.starred,
                tab: None,
                chat: app.chat.shown(pane.snapshot.session),
                of_run: false,
                rank: u32::try_from(pane.rank.0).ok(),
                place: None,
                handed: pane.handed,
                capped: pane.capped,
                account: pane.account.clone(),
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

/// Starts what restoring had skipped, each pane at the place it was saved in.
fn resume_skipped(app: &mut App) -> Task<Msg> {
    let mut held = std::mem::take(&mut app.restore.held);
    held.sort_by_key(|(place, _)| *place);
    let skipped: Vec<SavedPane> = held.iter().map(|(_, pane)| pane.clone()).collect();
    let open = restore::matched(&skipped, &live(app), false);
    let mut order: Vec<Option<SessionId>> = app
        .panes
        .iter()
        .map(|pane| Some(pane.snapshot.session))
        .collect();
    let mut wanted = Vec::new();
    for ((place, pane), running) in held.into_iter().zip(open) {
        if running.is_none() {
            let at = place.min(order.len());
            order.insert(at, None);
            wanted.push(pane);
        }
    }
    let gaps = order.iter().enumerate().filter(|(_, pane)| pane.is_none());
    let wanted: Vec<(usize, SavedPane)> = gaps.map(|(at, _)| at).zip(wanted).collect();
    app.restore.places = order
        .iter()
        .enumerate()
        .filter_map(|(at, session)| Some(((*session)?, at)))
        .collect();
    let at_place = |i: usize| {
        let session = app.panes.get(i)?.snapshot.session;
        app.restore.places.get(&session).copied()
    };
    let large = app.sessions.large.map(SessionId);
    let large = large.and_then(|session| app.restore.places.get(&session).copied());
    app.restore.saved.focus = at_place(app.focused).unwrap_or(0);
    app.restore.saved.large = large;
    begin(app, wanted)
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
                return resume_skipped(app);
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
