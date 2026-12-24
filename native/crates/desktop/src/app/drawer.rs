//! The shell drawer: a shell of its own under a pane, opened with Ctrl+` and started the first time. The supervisor
//! runs it as any session; the window keeps it out of the panes and ends it with its pane.

use super::{App, Msg};
use crate::pane::Pane;
use crate::restore::SavedDrawer;
use crate::settings_more::{DRAWER_MAX, DRAWER_MIN};
use commands::{Commands, Done};
use dawsha_core::ids::SessionId;
use dawsha_core::message::{Message, TerminalEventData};
use dawsha_core::snapshot::Snapshot;
use iced::keyboard::{self, key};
use iced::Task;
use std::collections::{HashMap, HashSet};

pub mod commands;

/// Request ids of drawers, apart from every other asker's: scheduled starts own `1 << 62` and up.
const REQUESTS: u64 = 1 << 61;
const REQUESTS_END: u64 = 1 << 62;
/// The drawer's head.
pub const HEAD: f32 = 30.0;
/// The grip over the head.
pub const GRIP: f32 = 8.0;
/// The most of a pane a drawer takes.
const SHARE: f32 = 0.65;

#[derive(Debug, Default)]
pub struct Drawer {
    pub open: bool,
    /// Whether typing goes to the drawer.
    pub focused: bool,
    pub session: Option<SessionId>,
    /// When the shell started, which with its id names it after the window was closed.
    started_at: Option<u64>,
    pub snapshot: Option<Snapshot>,
    /// The folder the shell started in.
    pub folder: String,
    /// The commands the shell reported as finished.
    done: Vec<Done>,
    /// The "Commands" view, while it stands in place of the live shell.
    pub commands: Option<Commands>,
    size: (u16, u16),
}

#[derive(Debug, Default)]
pub struct Drawers {
    /// By the session of the pane each hangs under.
    by_pane: HashMap<SessionId, Drawer>,
    asked: HashMap<u64, SessionId>,
    next: u64,
}

impl Drawers {
    pub fn get(&self, pane: SessionId) -> Option<&Drawer> {
        self.by_pane.get(&pane).filter(|drawer| drawer.open)
    }
}

#[derive(Debug, Clone)]
pub enum DrawerMsg {
    Toggle(usize),
    Focus(usize),
    Height(f32),
    NewSession(usize),
    /// The wheel or a touchpad over the drawer, in lines and parts of one.
    Wheel(SessionId, f32),
    /// Swaps the live shell and its list of commands.
    Commands(usize),
    Filter(usize, String),
    Fold(usize, usize),
    FoldAll(usize),
}

/// The height an open drawer takes in a pane this tall, grip and head included.
pub fn height(app: &App, pane: SessionId, pane_height: f32) -> f32 {
    if app.drawers.get(pane).is_none() {
        return 0.0;
    }
    f32::from(app.settings.more.shell_drawer_height)
        .min(pane_height * SHARE)
        .max(f32::from(DRAWER_MIN).min(pane_height * SHARE))
}

/// Where typing goes while the focused pane's drawer has it.
pub(super) fn input_target(app: &App) -> Option<SessionId> {
    let pane = app.panes.get(app.focused)?;
    let drawer = app.drawers.get(pane.snapshot.session)?;
    (drawer.focused && drawer.commands.is_none())
        .then_some(drawer.session)
        .flatten()
}

/// The connection to the supervisor is gone, and the drawers' shells with it.
pub(crate) fn lost(app: &mut App) {
    app.drawers.by_pane.clear();
    app.drawers.asked.clear();
}

/// Ctrl+`.
pub(super) fn is_toggle(event: &keyboard::Event) -> bool {
    matches!(event, keyboard::Event::KeyPressed {
        physical_key: key::Physical::Code(key::Code::Backquote),
        modifiers,
        ..
    } if modifiers.control() && !modifiers.alt() && !modifiers.shift())
}

/// The keyboard leaves every drawer for the panes.
pub(super) fn blur(app: &mut App) {
    for drawer in app.drawers.by_pane.values_mut() {
        drawer.focused = false;
    }
}

pub(super) fn update(app: &mut App, message: DrawerMsg) -> Task<Msg> {
    match message {
        DrawerMsg::Toggle(index) => toggle(app, index),
        DrawerMsg::Focus(index) => {
            let Some(pane) = app.panes.get(index) else {
                return Task::none();
            };
            let session = pane.snapshot.session;
            app.focused = index;
            blur(app);
            if let Some(drawer) = app.drawers.by_pane.get_mut(&session) {
                drawer.focused = true;
            }
        }
        DrawerMsg::Height(height) => {
            let height = height.clamp(f32::from(DRAWER_MIN), f32::from(DRAWER_MAX));
            super::change_settings(app, |s| s.more.shell_drawer_height = height as u16);
            super::panes::resize_all(app);
        }
        DrawerMsg::NewSession(index) => {
            let folder = app
                .panes
                .get(index)
                .and_then(|pane| app.drawers.get(pane.snapshot.session))
                .map(|drawer| drawer.folder.clone());
            if let Some(folder) = folder {
                super::launch::spawn_launcher(app, 0, Vec::new(), folder);
            }
        }
        DrawerMsg::Wheel(session, turned) => {
            // Shift keeps the wheel for the history, as in a pane.
            if !app.modifiers.shift()
                && super::pointer::wheel_to_program(app, session, turned / 3.0, None)
            {
                return Task::none();
            }
            let lines = super::pointer::whole_lines(&mut app.term.wheel_rest, session, turned);
            if lines != 0 {
                app.send(Message::Scroll { session, lines });
            }
        }
        DrawerMsg::Commands(index) => return commands::swap(app, index),
        DrawerMsg::Filter(index, text) => {
            if let Some(commands) = commands::of(app, index) {
                commands.filter = text;
            }
        }
        DrawerMsg::Fold(index, at) => {
            if let Some(commands) = commands::of(app, index) {
                if !commands.folded.remove(&at) {
                    commands.folded.insert(at);
                }
            }
        }
        DrawerMsg::FoldAll(index) => {
            if let Some(commands) = commands::of(app, index) {
                commands.fold_all();
            }
        }
    }
    Task::none()
}

fn toggle(app: &mut App, index: usize) {
    let Some(pane) = app.panes.get(index) else {
        return;
    };
    let owner = pane.snapshot.session;
    let folder = pane
        .launch
        .as_ref()
        .map_or_else(String::new, |launch| launch.cwd.clone());
    let open = app.drawers.by_pane.get(&owner).is_some_and(|d| d.open);
    if open {
        if let Some(drawer) = app.drawers.by_pane.get_mut(&owner) {
            drawer.open = false;
            drawer.focused = false;
            drawer.commands = None;
        }
        super::panes::resize_all(app);
        return;
    }
    if !folder.is_empty() && !dawsha_core::local_path::is_local(std::path::Path::new(&folder)) {
        app.status = "A shell cannot start in this folder.".to_string();
        return;
    }
    if super::restore::is_placeholder(owner) {
        app.status = "A shell cannot start in this folder.".to_string();
        return;
    }
    blur(app);
    let started =
        app.drawers.by_pane.get(&owner).is_some_and(|d| {
            d.session.is_some() || app.drawers.asked.values().any(|p| *p == owner)
        });
    let drawer = app.drawers.by_pane.entry(owner).or_default();
    drawer.open = true;
    drawer.focused = true;
    if !started {
        drawer.folder.clone_from(&folder);
        app.drawers.next += 1;
        let request = REQUESTS + app.drawers.next;
        app.drawers.asked.insert(request, owner);
        super::launch::spawn_request(app, 0, Vec::new(), folder, Some(request));
    }
    super::panes::resize_all(app);
}

/// Gives each open drawer's shell the cells that fit it.
pub(super) fn resize(app: &mut App, owner: SessionId, cols: u16, rows: u16) {
    let Some(drawer) = app.drawers.by_pane.get_mut(&owner) else {
        return;
    };
    let Some(session) = drawer.session else {
        return;
    };
    if drawer.size != (cols, rows) {
        drawer.size = (cols, rows);
        app.send(Message::Resize {
            session,
            cols,
            rows,
        });
    }
}

fn session_of(message: &Message) -> Option<SessionId> {
    match message {
        Message::Snapshot(snapshot) => Some(snapshot.session),
        Message::Delta(delta) => Some(delta.session),
        Message::Info { session, .. }
        | Message::Started { session, .. }
        | Message::PaneToken { session, .. }
        | Message::Links { session, .. }
        | Message::Scrolled { session, .. }
        | Message::Exit { session, .. }
        | Message::RecordingPaused { session, .. }
        | Message::TerminalEvent { session, .. } => Some(*session),
        _ => None,
    }
}

/// Keeps what belongs to a drawer; true when the message was one and the panes must not see it.
pub(super) fn take(app: &mut App, message: &Message) -> bool {
    if let Message::SpawnAskResult { request, session } = message {
        if !(REQUESTS..REQUESTS_END).contains(request) {
            return false;
        }
        if let Some(owner) = app.drawers.asked.remove(request) {
            match (app.drawers.by_pane.get_mut(&owner), session) {
                (Some(drawer), Some(session)) => {
                    drawer.session = Some(*session);
                    drawer.started_at = app.launches.remove(session).map(|l| l.started_at);
                }
                (Some(_), None) => {
                    app.drawers.by_pane.remove(&owner);
                    super::panes::resize_all(app);
                }
                // The pane closed while the shell was starting.
                (None, Some(session)) => app.send(Message::Kill { session: *session }),
                (None, None) => {}
            }
        }
        return true;
    }
    if let Message::History { request, rows, .. } = message {
        if !(REQUESTS..REQUESTS_END).contains(request) {
            return false;
        }
        for drawer in app.drawers.by_pane.values_mut() {
            let done = &drawer.done;
            if let Some(commands) = drawer.commands.as_mut() {
                if commands.request == Some(*request) {
                    commands.request = None;
                    commands.arrived(rows, done);
                }
            }
        }
        return true;
    }
    let Some(session) = session_of(message) else {
        return false;
    };
    let Some(owner) = app
        .drawers
        .by_pane
        .iter()
        .find(|(_, drawer)| drawer.session == Some(session))
        .map(|(owner, _)| *owner)
    else {
        return false;
    };
    match message {
        Message::Exit { .. } => {
            app.drawers.by_pane.remove(&owner);
            super::panes::resize_all(app);
        }
        Message::Started { started_at, .. } => {
            if let Some(drawer) = app.drawers.by_pane.get_mut(&owner) {
                drawer.started_at = Some(*started_at);
            }
        }
        Message::Snapshot(snapshot) => {
            if let Some(drawer) = app.drawers.by_pane.get_mut(&owner) {
                let first = drawer.snapshot.is_none();
                drawer.snapshot = Some(snapshot.clone());
                if first {
                    super::panes::resize_all(app);
                }
            }
        }
        Message::TerminalEvent {
            event:
                TerminalEventData::CommandFinished {
                    exit_code,
                    duration_ms,
                    command,
                    ..
                },
            ..
        } => {
            if let Some(drawer) = app.drawers.by_pane.get_mut(&owner) {
                let finished = Done {
                    command: command.clone(),
                    exit: Some(i64::from(*exit_code)),
                    duration_ms: *duration_ms,
                };
                commands::keep(&mut drawer.done, finished);
            }
            commands::read_history(app, owner);
        }
        Message::Delta(delta) => {
            if let Some(held) = app
                .drawers
                .by_pane
                .get_mut(&owner)
                .and_then(|drawer| drawer.snapshot.as_mut())
            {
                match held.apply(delta) {
                    Ok(next) => *held = next,
                    Err(_) => held.seq = delta.seq,
                }
            }
        }
        _ => {}
    }
    true
}

fn named(pane: &Pane) -> Option<(u64, u64)> {
    pane.launch
        .as_ref()
        .map(|launch| (pane.snapshot.session.0, launch.started_at))
}

/// The drawers' shells, for the window's saved state.
pub(super) fn remembered(app: &App) -> Vec<SavedDrawer> {
    app.panes
        .iter()
        .filter_map(|pane| {
            let drawer = app.drawers.by_pane.get(&pane.snapshot.session)?;
            Some(SavedDrawer {
                owner: named(pane)?,
                shell: (drawer.session?.0, drawer.started_at?),
                folder: drawer.folder.clone(),
                open: drawer.open,
            })
        })
        .collect()
}

/// A shell the supervisor kept from a drawer goes back under its pane. One whose pane is gone stays a pane, so
/// that it can still be seen and ended.
pub(super) fn adopt(app: &mut App, saved: &[SavedDrawer]) {
    for drawer in saved {
        let running: Vec<_> = app.panes.iter().map(named).collect();
        let Some(i) = crate::restore::drawer_shell(drawer, &running) else {
            continue;
        };
        let pane = app.panes.remove(i);
        app.commands.remove(&pane.snapshot.session);
        app.focused = app.focused.min(app.panes.len().saturating_sub(1));
        app.drawers.by_pane.insert(
            SessionId(drawer.owner.0),
            Drawer {
                open: drawer.open,
                session: Some(pane.snapshot.session),
                started_at: Some(drawer.shell.1),
                snapshot: Some(pane.snapshot),
                folder: drawer.folder.clone(),
                ..Drawer::default()
            },
        );
    }
}

/// Ends the shells of panes that are gone.
pub(super) fn prune(app: &mut App) {
    if app.drawers.by_pane.is_empty() {
        return;
    }
    let live: HashSet<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    end(app, |owner| !live.contains(&owner));
}

/// Ends every drawer's shell, as the window quits.
pub(super) fn close_all(app: &mut App) {
    end(app, |_| true);
}

fn end(app: &mut App, gone: impl Fn(SessionId) -> bool) {
    let ended: Vec<SessionId> = app
        .drawers
        .by_pane
        .iter()
        .filter(|(owner, _)| gone(**owner))
        .filter_map(|(_, drawer)| drawer.session)
        .collect();
    app.drawers.by_pane.retain(|owner, _| !gone(*owner));
    for session in ended {
        app.send(Message::Kill { session });
    }
}
