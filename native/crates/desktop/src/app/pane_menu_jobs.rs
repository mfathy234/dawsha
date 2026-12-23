//! What the pane menu's entries do, and the jobs that first read the session's history.

use super::pane_menu::PaneMenuMsg;
use super::term_tools::ask;
use super::{App, Msg};
use crate::term_state::Want;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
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
        PaneMenuMsg::Find(_) => super::term_find::update(app, super::term_find::FindMsg::Open),
        PaneMenuMsg::Replay(_) => super::update(
            app,
            Msg::Timeline(super::session_timeline::TimelineMsg::Replay),
        ),
        PaneMenuMsg::Export(_) => {
            ask(app, id, Want::Export);
            Task::none()
        }
        PaneMenuMsg::CopyReply(_) => super::term_copy::reply(app),
        PaneMenuMsg::CopyPrompt(_) => super::term_copy::prompt(app),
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
