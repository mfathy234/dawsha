//! Handing a pane's chat to another agent: the questions asked first, waiting for the agent that leaves or the one that
//! starts, and the handover itself.

use super::session::request_for;
use super::{position, App, Msg};
use crate::chat::{composer_bytes, ChatState};
use crate::chat_compose::{detect_terminal_menu, read_ask, screen_tail, SCREEN_ROWS};
use crate::chat_handover::{
    delivery, divider_text, pointer_prompt, write_handover, Delivery, Handover,
};
use crate::chat_log::{read_log, LogRead};
use crate::pane::{Kind, Pane};
use crate::services::now_millis;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_status::rules::RuleState;
use iced::Task;
use std::path::PathBuf;

/// The folder handover files are written to.
pub(super) const HANDOVER_DIR: &str = "dawsha-relay";

#[derive(Debug, Clone)]
pub enum SwitchMsg {
    /// An open session was named in a menu or on the limit card.
    Pick(SessionId),
    Confirm,
    Cancel,
    StopAndSwitch,
    WhenDone,
    /// Start this agent in the chat's folder and hand it the chat.
    Start(Kind),
}

/// An agent that was started for this chat and has not shown its box yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Starting {
    pub kind: Kind,
    pub folder: String,
    /// The sessions that were open before it.
    pub known: Vec<SessionId>,
}

pub(super) fn update(app: &mut App, message: SwitchMsg) -> Task<Msg> {
    match message {
        SwitchMsg::Pick(to) => return pick(app, to),
        SwitchMsg::Confirm => {
            if let Some(to) = app.chat.confirm_to.take() {
                return begin(app, to);
            }
        }
        SwitchMsg::Cancel => {
            app.chat.confirm_to = None;
            app.chat.ask_working = None;
            app.chat.switch_waiting = None;
            app.chat.starting = None;
        }
        SwitchMsg::StopAndSwitch => {
            if let Some(to) = app.chat.ask_working.take() {
                app.chat.switch_waiting = Some(to);
                return super::chat_view::interrupt(app);
            }
        }
        SwitchMsg::WhenDone => app.chat.switch_waiting = app.chat.ask_working.take(),
        SwitchMsg::Start(kind) => start(app, kind),
    }
    Task::none()
}

/// A session this chat already ran in takes it back at once; any other is asked about first.
pub(super) fn pick(app: &mut App, to: SessionId) -> Task<Msg> {
    app.chat.compose.menu = None;
    app.chat.compose.preview = None;
    if app.chat.stretches.iter().any(|leg| leg.session == to) {
        return begin(app, to);
    }
    app.chat.confirm_to = Some(to);
    Task::none()
}

fn start(app: &mut App, kind: Kind) {
    app.chat.compose.menu = None;
    let folder = app
        .chat
        .active_session()
        .and_then(|session| position(app, session))
        .and_then(|at| app.panes[at].launch.as_ref())
        .map(|launch| launch.cwd.clone());
    let index = super::LAUNCHERS.iter().position(|(k, _, _)| *k == kind);
    let (Some(folder), Some(index)) = (folder, index) else {
        app.chat.error = Some(format!("{} cannot be started here.", kind.label()));
        return;
    };
    let known = app.panes.iter().map(|p| p.snapshot.session).collect();
    if super::launch::spawn_launcher(app, index, Vec::new(), folder.clone()).is_none() {
        app.chat.error = Some(format!("{} could not be started.", kind.label()));
        return;
    }
    app.chat.starting = Some(Starting {
        kind,
        folder,
        known,
    });
}

/// Whether the agent's input box is on screen with no question in front of it.
pub(super) fn ready(pane: &Pane) -> bool {
    let tail = screen_tail(&pane.reading_lines(), SCREEN_ROWS);
    !pane.ended()
        && pane.activity != Some(RuleState::Working)
        && tail.contains(['\u{203a}', '\u{276f}', '>'])
        && !super::pr_watch::asks_now(pane)
        && !detect_terminal_menu(&tail)
        && read_ask(&tail).is_none()
}

/// Moves a waiting switch on once the agent it waits for can take it.
pub(super) fn tick(app: &mut App) -> Task<Msg> {
    let active = app.chat.active_session();
    if let Some(to) = app.chat.switch_waiting {
        let working = active
            .and_then(|session| position(app, session))
            .is_some_and(|at| app.panes[at].activity == Some(RuleState::Working));
        if !working && !app.chat.switching {
            app.chat.switch_waiting = None;
            return read_target(app, to);
        }
    }
    let Some(wanted) = app.chat.starting.clone() else {
        return Task::none();
    };
    let found = app.panes.iter().find(|pane| {
        pane.kind == wanted.kind
            && !wanted.known.contains(&pane.snapshot.session)
            && pane.launch.as_ref().is_some_and(|l| l.cwd == wanted.folder)
    });
    match found.filter(|pane| ready(pane)).map(|p| p.snapshot.session) {
        Some(to) => {
            app.chat.starting = None;
            begin(app, to)
        }
        None => Task::none(),
    }
}

/// Starts handing the chat over to another agent pane, asking first when the agent that leaves is still working.
pub(super) fn begin(app: &mut App, to: SessionId) -> Task<Msg> {
    if app.chat.switching || app.chat.active_session() == Some(to) {
        return Task::none();
    }
    let working = app
        .chat
        .active_session()
        .and_then(|session| position(app, session))
        .is_some_and(|at| app.panes[at].activity == Some(RuleState::Working));
    if working {
        app.chat.compose.menu = None;
        app.chat.compose.preview = None;
        app.chat.ask_working = Some(to);
        return Task::none();
    }
    read_target(app, to)
}

/// The target's log is read first, to know which part of it is the new stretch.
fn read_target(app: &mut App, to: SessionId) -> Task<Msg> {
    let Some(pane) = app.panes.iter().find(|pane| pane.snapshot.session == to) else {
        return Task::none();
    };
    if pane.kind.agent().is_none() || pane.ended() {
        app.chat.error = Some(format!(
            "{} is not an agent that can take the chat.",
            pane.name
        ));
        return Task::none();
    }
    let request = request_for(pane);
    app.chat.compose.menu = None;
    app.chat.compose.preview = None;
    app.chat.switching = true;
    app.chat.switch_request = app.chat.switch_request.saturating_add(1);
    let switch_request = app.chat.switch_request;
    let homes = app.locations.sessions.clone();
    crate::work::perform(
        async move { read_log(homes.as_ref(), request, None) },
        move |result| Msg::ChatSwitched(to, switch_request, result),
    )
}

fn expected(app: &App, request: u64) -> bool {
    app.chat.switching && app.chat.switch_request == request
}

/// Why the handover cannot be typed into the target now.
fn refused(app: &App, to: SessionId) -> Option<String> {
    let at = position(app, to)?;
    let pane = &app.panes[at];
    let tail = screen_tail(&pane.reading_lines(), SCREEN_ROWS);
    super::pr_watch::refusal_of(pane).or_else(|| {
        (detect_terminal_menu(&tail) || read_ask(&tail).is_some()).then(|| {
            format!(
                "{} is showing a question. Answer it, then switch.",
                pane.name
            )
        })
    })
}

/// The target's log is read: the handover is built and typed in, then the chat moves to that agent.
pub(super) fn finish(
    app: &mut App,
    to: SessionId,
    request: u64,
    result: Result<LogRead, String>,
) -> Task<Msg> {
    if !expected(app, request) {
        return Task::none();
    }
    let read = match result {
        Ok(read) => read,
        Err(error) => {
            app.chat.switching = false;
            app.chat.error = Some(format!("The chat could not be handed over: {error}"));
            return Task::none();
        }
    };
    let Some(index) = position(app, to) else {
        app.chat.switching = false;
        return Task::none();
    };
    let kind = app.panes[index].kind;
    let handover = super::chat::build_handover(app, to, kind);
    if delivery(&handover) == Delivery::Inline {
        let text = handover.text.clone();
        return complete(app, to, read, handover, text, None);
    }
    let from = app.chat.active_session().map_or(0, |session| session.0);
    let name = format!("handover-{from}-{}.md", now_millis());
    let relay = app
        .chat
        .relay_id
        .clone()
        .unwrap_or_else(|| format!("session-{}", to.0));
    let folder = std::env::temp_dir().join(HANDOVER_DIR);
    let text = handover.text.clone();
    crate::work::perform(
        async move { write_handover(&folder, &relay, &name, &text).map_err(|error| error.to_string()) },
        move |result| Msg::HandoverWritten(to, request, read, handover, result),
    )
}

/// The handover file was written; only now switch the chat and send its pointer.
pub(super) fn written(
    app: &mut App,
    to: SessionId,
    request: u64,
    read: LogRead,
    handover: Handover,
    result: Result<PathBuf, String>,
) -> Task<Msg> {
    if !expected(app, request) {
        return Task::none();
    }
    let path = match result {
        Ok(path) => path,
        Err(error) => {
            app.chat.switching = false;
            app.chat.error = Some(format!("Could not save the handover transcript: {error}"));
            return Task::none();
        }
    };
    let text = pointer_prompt(&handover, &path);
    complete(app, to, read, handover, text, Some(path))
}

fn complete(
    app: &mut App,
    to: SessionId,
    read: LogRead,
    handover: Handover,
    text: String,
    path: Option<PathBuf>,
) -> Task<Msg> {
    app.chat.switching = false;
    let Some(index) = position(app, to) else {
        return Task::none();
    };
    if let Some(refusal) = refused(app, to) {
        app.chat.error = Some(refusal);
        return Task::none();
    }
    let kind = app.panes[index].kind;
    let Some(bytes) = composer_bytes(&text) else {
        app.chat.error = Some("The handover transcript is empty.".into());
        return Task::none();
    };
    let divider = divider_text(kind.label(), &handover);
    app.chat.switch(to, kind, read.handovers, divider);
    let stretch = app.chat.stretches.len() - 1;
    app.chat.got.insert(stretch, handover.text);
    super::pip_life::happened(
        app,
        crate::pip_life::PipEvent::Handover {
            name: "The chat".into(),
            to: kind.label().into(),
        },
    );
    app.chat.handover_file = path;
    app.chat.error = None;
    follow_agent(app, to);
    app.send(Message::Input { session: to, bytes });
    let after = Task::batch([
        super::chat::submit_later(to, kind),
        super::chat::read_active(app),
        super::chat::commands_for_active(app),
    ]);
    super::chat_panes::tagged(to, after)
}

/// The chat moves to the pane of the agent that now answers. What was typed for the old session stays with it.
fn follow_agent(app: &mut App, to: SessionId) {
    let Some(from) = app.chat.selected().filter(|from| *from != to) else {
        return;
    };
    let looking = position(app, from) == Some(app.focused);
    let mut moved = app.chat.remove(from).unwrap_or_default();
    let mut left = ChatState::default();
    let mut there = app.chat.remove(to).unwrap_or_default();
    left.set_draft(&moved.draft);
    left.attachments = std::mem::take(&mut moved.attachments);
    moved.set_draft(&there.draft);
    moved.attachments = std::mem::take(&mut there.attachments);
    let (kept, mut pending): (Vec<_>, Vec<_>) = std::mem::take(&mut moved.compose.pending)
        .into_iter()
        .partition(|item| item.session == from);
    pending.append(&mut there.compose.pending);
    left.compose.pending = kept;
    moved.compose.pending = pending;
    moved.shown = true;
    if !left.draft.is_empty() || !left.compose.pending.is_empty() {
        app.chat.insert(from, left);
    }
    app.chat.insert(to, moved);
    app.chat.select(Some(to));
    if let Some(at) = position(app, to).filter(|_| looking) {
        app.focused = at;
    }
}
