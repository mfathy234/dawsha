//! What the pane menu's entries do, and the jobs that first read the session's history.

use super::pane_menu::PaneMenuMsg;
use super::term_tools::ask;
use super::{App, Msg};
use crate::term_state::{Open, Want};
use dawsha_core::ids::SessionId;
use dawsha_core::message::{HistoryRow, Message};
use iced::Task;

fn position(app: &App, session: u64) -> Option<usize> {
    app.panes
        .iter()
        .position(|p| p.snapshot.session.0 == session)
}

pub(super) fn run(app: &mut App, message: PaneMenuMsg) -> Task<Msg> {
    let session = match &message {
        PaneMenuMsg::Sub(_) | PaneMenuMsg::Exported(_) | PaneMenuMsg::HandoffReady(..) => {
            return Task::none()
        }
        PaneMenuMsg::Move(s, _)
        | PaneMenuMsg::Large(s)
        | PaneMenuMsg::Pin(s)
        | PaneMenuMsg::Terminal(s, _)
        | PaneMenuMsg::Find(s)
        | PaneMenuMsg::Replay(s)
        | PaneMenuMsg::Export(s)
        | PaneMenuMsg::CopyReply(s)
        | PaneMenuMsg::CopyPrompt(s)
        | PaneMenuMsg::Clear(s)
        | PaneMenuMsg::Restart(s)
        | PaneMenuMsg::Handoff(s, _)
        | PaneMenuMsg::Timeline(s)
        | PaneMenuMsg::Run(s, _) => *s,
    };
    let Some(i) = position(app, session) else {
        return Task::none();
    };
    let id = SessionId(session);
    let focus = super::update(app, Msg::Focus(i));
    let next = match message {
        PaneMenuMsg::Sub(_) | PaneMenuMsg::Exported(_) | PaneMenuMsg::HandoffReady(..) => {
            Task::none()
        }
        PaneMenuMsg::Move(_, to) => {
            move_pane(app, i, to);
            Task::none()
        }
        PaneMenuMsg::Large(_) => {
            app.sessions.large = Some(session);
            super::panes::resize_all(app);
            Task::none()
        }
        PaneMenuMsg::Pin(_) => {
            pin(app, session);
            Task::none()
        }
        PaneMenuMsg::Terminal(_, launcher) => {
            let pane = &app.panes[i];
            let folder = pane
                .launch
                .as_ref()
                .map(|launch| launch.cwd.clone())
                .or_else(|| pane.folder.clone())
                .unwrap_or_default();
            super::launch::spawn_launcher(app, launcher, Vec::new(), folder);
            Task::none()
        }
        PaneMenuMsg::Find(_) => {
            ask(app, id, Want::Find);
            Task::none()
        }
        PaneMenuMsg::Replay(_) => super::update(
            app,
            Msg::Timeline(super::session_timeline::TimelineMsg::Replay),
        ),
        PaneMenuMsg::Export(_) => {
            ask(app, id, Want::Export);
            Task::none()
        }
        PaneMenuMsg::CopyReply(_) => {
            ask(app, id, Want::CopyReply);
            Task::none()
        }
        PaneMenuMsg::CopyPrompt(_) => copy_prompt(app, i),
        PaneMenuMsg::Clear(_) => {
            clear(app, i);
            Task::none()
        }
        PaneMenuMsg::Restart(_) => {
            super::account_resume::restart_pane(app, i);
            Task::none()
        }
        PaneMenuMsg::Handoff(_, launcher) => {
            ask(app, id, Want::Handoff(launcher));
            Task::none()
        }
        PaneMenuMsg::Timeline(_) => super::update(
            app,
            Msg::Timeline(super::session_timeline::TimelineMsg::Open),
        ),
        PaneMenuMsg::Run(_, message) => super::update(app, *message),
    };
    Task::batch([focus, next])
}

fn move_pane(app: &mut App, from: usize, to: usize) {
    if from == to || to >= app.panes.len() {
        return;
    }
    let pane = app.panes.remove(from);
    app.panes.insert(to, pane);
    app.focused = to;
    super::panes::resize_all(app);
}

/// Pins the pane beside a maximised one, taking the place from any other, or unpins it.
fn pin(app: &mut App, session: u64) {
    let Some(i) = position(app, session) else {
        return;
    };
    let on = !app.panes[i].mine.pinned;
    let others: Vec<u64> = app
        .panes
        .iter()
        .filter(|p| p.mine.pinned)
        .map(|p| p.snapshot.session.0)
        .collect();
    for other in others {
        super::care::change(app, other, |mine| mine.pinned = false);
    }
    super::care::change(app, session, |mine| mine.pinned = on);
    super::panes::resize_all(app);
}

fn copy_prompt(app: &mut App, i: usize) -> Task<Msg> {
    let snapshot = &app.panes[i].snapshot;
    match crate::pane_text::prompt(&snapshot.lines, usize::from(snapshot.cols)) {
        Some(text) => {
            let count = text.chars().count();
            let s = if count == 1 { "" } else { "s" };
            app.status = format!("Copied the prompt ({count} character{s})");
            iced::clipboard::write(text)
        }
        None => {
            app.status = "Nothing typed yet".into();
            Task::none()
        }
    }
}

fn clear(app: &mut App, i: usize) {
    if !app.term.can_clear {
        return;
    }
    let session = app.panes[i].snapshot.session;
    app.send(Message::ClearHistory { session });
    app.panes[i].offset = 0;
    app.panes[i].selection = None;
    app.term.cache.remove(&session);
    app.term.pending.retain(|_, (each, _)| *each != session);
    app.status = "Scrollback cleared".into();
}

/// Copies what the agent wrote after the last prompt, else what is on the screen.
pub(super) fn copy_reply(app: &mut App, session: SessionId, rows: &[HistoryRow]) -> Task<Msg> {
    let prompt = app
        .term
        .blocks(session)
        .iter()
        .rev()
        .find(|block| block.kind == crate::term_blocks::BlockKind::Prompt)
        .map(|block| block.start);
    let (text, note) = match prompt {
        Some(row) => (crate::pane_text::reply(rows, Some(row)), ""),
        None => {
            let top = app.term.cache.get(&session).map_or(0, |c| c.screen_top);
            let screen = rows.get(top..).unwrap_or_default();
            let note = " of the visible screen (no prompt sent yet)";
            (crate::pane_text::reply(screen, None), note)
        }
    };
    if text.is_empty() {
        app.status = "Nothing to copy yet.".into();
        return Task::none();
    }
    let lines = text.lines().count();
    let s = if lines == 1 { "" } else { "s" };
    app.status = format!("Copied {lines} line{s}{note}");
    iced::clipboard::write(text)
}

pub(super) fn find(app: &mut App, session: SessionId) -> Task<Msg> {
    app.term.open = Some((
        session,
        Open::Find {
            query: String::new(),
            at: 0,
        },
    ));
    iced::widget::operation::focus(super::term_tools::find_id())
}
