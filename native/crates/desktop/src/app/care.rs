//! Renaming, pinning, tagging, noting and snoozing a session: what each does to the panes and the
//! settings file, and what brings the given name back after a restart.

use super::panes::resize_all;
use super::{change_settings, App, Msg};
use crate::care::{clean_name, should_wake, snooze_for, Mine, SnoozeChoice, Tag};
use crate::frame::model::State;
use crate::pane::{name_panes, Kind};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::Task;
use std::time::{SystemTime, UNIX_EPOCH};

/// The id of the name field in a session's row.
pub const NAME_ID: &str = "sidebar-session-name";
/// The id of the field of the note dialog.
pub const NOTE_ID: &str = "care-note";

/// The open care dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Note {
        session: u64,
        text: String,
    },
    Snooze {
        session: u64,
        /// Whether the session has a pull request whose checks can be waited for.
        checks: bool,
    },
}

/// What the care features hold while the window runs.
#[derive(Debug, Default)]
pub struct CareState {
    /// The session being renamed in its row and the text typed so far.
    pub renaming: Option<(u64, String)>,
    pub dialog: Option<Dialog>,
    /// Whether the "Snoozed" fold is open.
    pub snoozed_open: bool,
}

/// A session action.
#[derive(Debug, Clone)]
pub enum CareMsg {
    Rename(u64),
    RenameText(String),
    RenameSave,
    Pin(u64, bool),
    KeepHere(u64, bool),
    Tag(u64, Option<Tag>),
    Note(u64),
    NoteText(String),
    NoteSave,
    Snooze(u64),
    SnoozeFor(u64, SnoozeChoice),
    Wake(u64),
    ToggleSnoozed,
}

pub(crate) fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn at(app: &App, session: u64) -> Option<usize> {
    app.panes
        .iter()
        .position(|p| p.snapshot.session.0 == session)
}

/// The key a pane is saved under; None until the supervisor has said when its program started.
fn saved_key(app: &App, i: usize) -> Option<String> {
    let pane = app.panes.get(i)?;
    let started = pane.launch.as_ref()?.started_at;
    Some(super::files::scm::baseline_key(
        pane.snapshot.session,
        started,
    ))
}

fn agent_of(kind: Kind) -> Option<&'static str> {
    kind.agent()
}

/// Writes what is remembered about pane `i` to the settings file.
pub(super) fn persist(app: &mut App, i: usize) {
    let Some(key) = saved_key(app, i) else {
        return;
    };
    let pane = &app.panes[i];
    let mine = pane.mine.clone();
    let session = agent_of(pane.kind).zip(pane.agent_session.clone());
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .unwrap_or_default();
    let project = super::sidebar::sessions(app)
        .into_iter()
        .find(|s| s.pane == i)
        .map(|s| s.project)
        .unwrap_or(folder);
    change_settings(app, |settings| {
        settings.care.set_mine(&key, &mine);
        if let Some((agent, id)) = session {
            let given = (mine.name.as_deref(), mine.tag);
            settings
                .care
                .keep((agent, &id), &project, given, now_millis());
        }
    });
}

/// Gives pane `i` what was saved for it, or saves what was set before its start was known.
pub(super) fn restore(app: &mut App, i: usize) {
    let Some(key) = saved_key(app, i) else {
        return;
    };
    let session = app.panes[i].snapshot.session;
    let Some(i) = super::position(app, session) else {
        return;
    };
    match app.settings.care.mine(&key) {
        Some(mine) => {
            let zoomed = mine.zoom.is_some();
            app.panes[i].mine = mine;
            if zoomed {
                super::panes::resize_all(app);
            }
            name_panes(&mut app.panes);
            if app.focused == i && app.panes[i].mine.snooze.is_some() {
                app.focused = awake(app).unwrap_or(i);
            }
        }
        None if app.panes[i].mine != Mine::default() => persist(app, i),
        None => {}
    }
}

/// A session started again has a new id: what was remembered for the one before moves to it. A pane
/// without a program keeps it where it was.
pub(super) fn carry_over(app: &mut App, i: usize, before: (u64, u64)) {
    let old = super::files::scm::baseline_key(SessionId(before.0), before.1);
    let new = saved_key(app, i);
    if new
        .as_deref()
        .is_some_and(|key| key == old || app.settings.care.mine(key).is_some())
    {
        return;
    }
    let Some(mine) = app.settings.care.mine(&old) else {
        return;
    };
    app.panes[i].mine = mine;
    if new.is_some() {
        change_settings(app, |s| s.care.forget(|saved| saved == old));
        persist(app, i);
    }
}

/// A pane was matched to a saved agent session: a resumed one takes back its name and tag, and a
/// named one has them kept under that session.
pub(super) fn matched(app: &mut App, i: usize) {
    let Some(pane) = app.panes.get(i) else { return };
    let Some((agent, id)) = agent_of(pane.kind).zip(pane.agent_session.clone()) else {
        return;
    };
    let untouched = pane.mine.name.is_none() && pane.mine.tag.is_none();
    if untouched {
        let Some((name, tag)) = app.settings.care.kept(agent, &id) else {
            return;
        };
        app.panes[i].mine.name = name;
        app.panes[i].mine.tag = tag;
        name_panes(&mut app.panes);
        title_recording(app, i);
    }
    persist(app, i);
}

/// Forgets a session that was closed. Its name stays with the saved agent session.
pub(super) fn forget(app: &mut App, i: usize) {
    if let Some(key) = saved_key(app, i) {
        change_settings(app, |s| s.care.forget(|saved| saved == key));
    }
}

pub(super) fn change(app: &mut App, session: u64, edit: impl FnOnce(&mut Mine)) {
    let Some(i) = at(app, session) else { return };
    let before = app.panes[i].mine.name.clone();
    edit(&mut app.panes[i].mine);
    name_panes(&mut app.panes);
    persist(app, i);
    if app.panes[i].mine.name != before {
        title_recording(app, i);
    }
}

/// A named agent session gives its recording the same title.
fn title_recording(app: &mut App, i: usize) {
    let Some(pane) = app.panes.get(i).filter(|p| agent_of(p.kind).is_some()) else {
        return;
    };
    let session = pane.snapshot.session;
    if let Some(title) = pane.mine.name.clone() {
        app.send(Message::SetRecordingTitle { session, title });
    }
}

/// Ends a rename in the row, keeping the name when `save` and it says something new.
pub(super) fn finish_rename(app: &mut App, save: bool) {
    let Some((session, text)) = app.sidebar.care.renaming.take() else {
        return;
    };
    let Some(i) = at(app, session) else { return };
    let typed = clean_name(&text).filter(|name| *name != app.panes[i].name);
    if let Some(name) = typed.filter(|_| save) {
        change(app, session, |mine| mine.name = Some(name));
    }
}

/// Opens whatever hides the row of pane `i`.
fn reveal(app: &mut App, i: usize) {
    app.sidebar.filter.clear();
    let project = super::sidebar::sessions(app)
        .into_iter()
        .find(|s| s.pane == i)
        .map(|s| s.project);
    let prefs = &mut app.settings.sidebar;
    prefs.collapsed = false;
    prefs.folded.retain(|id| Some(id) != project.as_ref());
}

fn start_rename(app: &mut App, session: u64) -> Task<Msg> {
    let Some(i) = at(app, session) else {
        return Task::none();
    };
    app.sidebar.care.renaming = Some((session, app.panes[i].name.clone()));
    reveal(app, i);
    Task::batch([
        iced::widget::operation::focus(NAME_ID),
        iced::widget::operation::select_all(NAME_ID),
    ])
}

/// The first awake pane, for the focus to move to.
fn awake(app: &App) -> Option<usize> {
    app.panes.iter().position(|p| p.mine.snooze.is_none())
}

fn snooze(app: &mut App, session: u64, choice: SnoozeChoice) {
    let Some(i) = at(app, session) else { return };
    let snooze = snooze_for(choice, now_millis());
    let words = snooze.label.to_lowercase();
    change(app, session, |mine| mine.snooze = Some(snooze));
    if app.focused == i {
        app.focused = awake(app).unwrap_or(i);
    }
    app.status = format!("{} snoozed: {words}.", app.panes[i].name);
    resize_all(app);
}

pub(super) fn wake(app: &mut App, session: u64) {
    if at(app, session).is_some_and(|i| app.panes[i].mine.snooze.is_some()) {
        change(app, session, |mine| mine.snooze = None);
        resize_all(app);
    }
}

/// Brings back the sessions whose time or condition has come.
pub(super) fn wake_due(app: &mut App) {
    let now = now_millis();
    let due: Vec<u64> = app
        .panes
        .iter()
        .filter_map(|pane| {
            let snooze = pane.mine.snooze.as_ref()?;
            let id = pane.snapshot.session;
            let needs = super::sidebar::pane_state(pane) == State::Needs;
            let pending = app
                .pr_watch
                .states
                .get(&super::pr_watch::key_of(id))
                .map(|pr| pr.pending > 0 || pr.phase == "running");
            should_wake(snooze, now, needs, pending).then_some(id.0)
        })
        .collect();
    for session in &due {
        wake(app, *session);
    }
    if let Some(i) = due.first().and_then(|s| at(app, *s)) {
        app.status = match due.len() {
            1 => format!("“{}” is back.", app.panes[i].name),
            n => format!("{n} snoozed sessions are back."),
        };
    }
}

/// Applies one session action.
pub(super) fn update(app: &mut App, msg: CareMsg) -> Task<Msg> {
    match msg {
        CareMsg::Rename(session) => return start_rename(app, session),
        CareMsg::RenameText(text) => {
            if let Some((_, typed)) = app.sidebar.care.renaming.as_mut() {
                *typed = text.chars().take(crate::care::NAME_MAX).collect();
            }
        }
        CareMsg::RenameSave => finish_rename(app, true),
        CareMsg::Pin(session, on) => change(app, session, |mine| mine.starred = on),
        CareMsg::KeepHere(session, on) => {
            change(app, session, |mine| mine.keep_here = on);
            if on {
                app.sidebar.finished.remove(&session);
            }
        }
        CareMsg::Tag(session, tag) => change(app, session, |mine| mine.tag = tag),
        CareMsg::Note(session) => {
            if let Some(i) = at(app, session) {
                let text = app.panes[i].mine.note.as_ref().map(|n| n.text.clone());
                app.sidebar.care.dialog = Some(Dialog::Note {
                    session,
                    text: text.unwrap_or_default(),
                });
                return iced::widget::operation::focus(NOTE_ID);
            }
        }
        CareMsg::NoteText(typed) => {
            if let Some(Dialog::Note { text, .. }) = app.sidebar.care.dialog.as_mut() {
                *text = typed;
            }
        }
        CareMsg::NoteSave => {
            if let Some(Dialog::Note { session, text }) = app.sidebar.care.dialog.clone() {
                let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if clean.chars().count() <= crate::care::NOTE_MAX {
                    app.sidebar.care.dialog = None;
                    let note = (!clean.is_empty()).then(|| crate::care::Note {
                        text: clean,
                        at: now_millis(),
                    });
                    change(app, session, |mine| mine.note = note);
                }
            }
        }
        CareMsg::Snooze(session) => {
            if let Some(i) = at(app, session) {
                let key = super::pr_watch::key_of(app.panes[i].snapshot.session);
                app.sidebar.care.dialog = Some(Dialog::Snooze {
                    session,
                    checks: app.pr_watch.states.contains_key(&key),
                });
            }
        }
        CareMsg::SnoozeFor(session, choice) => {
            app.sidebar.care.dialog = None;
            snooze(app, session, choice);
        }
        CareMsg::Wake(session) => wake(app, session),
        CareMsg::ToggleSnoozed => app.sidebar.care.snoozed_open = !app.sidebar.care.snoozed_open,
    }
    Task::none()
}
