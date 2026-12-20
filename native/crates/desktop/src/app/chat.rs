//! The Chat view's messages: opening it, reading the active agent's log off the window's thread every second, typing the
//! composer's text into the active agent, and handing the chat over to another agent pane with its catch-up text.

use super::session::request_for;
use super::{position, App, Layout, Msg};
use crate::chat::{composer_bytes, skill_commands, submit_delay, RowKind, SUBMIT};
use crate::chat_handover::{
    catch_up_handover, delivery, divider_text, join_handover, pointer_prompt, write_handover,
    Delivery, Handover,
};
use crate::chat_log::{read_log, LogRead};
use crate::pane::Kind;
use crate::services::now_millis;
use dawsha_chat::commands::list_with_skills;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::widget::{operation, Id};
use iced::Task;
use std::path::PathBuf;
use std::time::Instant;

/// The folder handover files are written to.
const HANDOVER_DIR: &str = "dawsha-relay";

/// The composer's input id, so the window can focus it when the chat opens.
pub fn composer_id() -> Id {
    Id::new("chat-composer")
}

/// Opens the chat on the focused agent pane (or the first agent pane); with no agent pane, the window goes back to the grid.
pub(super) fn open(app: &mut App) -> Task<Msg> {
    let focused = app
        .panes
        .get(app.focused)
        .map(|pane| (app.focused, pane.kind));
    let first = app
        .panes
        .iter()
        .enumerate()
        .find(|(_, pane)| pane.kind.agent().is_some())
        .map(|(index, pane)| (index, pane.kind));
    let Some((index, kind)) = focused.filter(|(_, kind)| kind.agent().is_some()).or(first) else {
        app.layout = Layout::Grid;
        app.status = "Start Claude Code, Codex or Antigravity to open the chat.".into();
        return Task::none();
    };
    let session = app.panes[index].snapshot.session;
    app.chat.start(session, kind);
    app.focused = index;
    Task::batch([
        read_active(app),
        commands_for_active(app),
        operation::focus(composer_id()),
    ])
}

/// Reads the active agent's log, unless a read is already running or nothing takes the composer.
pub(super) fn read_active(app: &mut App) -> Task<Msg> {
    if app.chat.loading {
        return Task::none();
    }
    let Some(stretch) = app.chat.stretches.last() else {
        return Task::none();
    };
    let (session, part) = (stretch.session, stretch.part);
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
    else {
        return Task::none();
    };
    let request = request_for(pane);
    app.chat.loading = true;
    let homes = app.locations.sessions.clone();
    Task::perform(
        async move { read_log(homes.as_ref(), request, part) },
        move |result| Msg::ChatRead(session, result),
    )
}

/// Lists the slash commands and skills the active agent offers, off the window's thread.
pub(super) fn commands_for_active(app: &App) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
    else {
        return Task::none();
    };
    let Some(agent) = pane.kind.agent() else {
        return Task::none();
    };
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| PathBuf::from(&launch.cwd))
        .unwrap_or_default();
    let (user_root, skills) = (
        app.locations
            .skills
            .as_ref()
            .map(|skills| match agent {
                "codex" => skills.homes.codex.clone(),
                _ => skills.homes.claude.clone(),
            })
            .unwrap_or_default(),
        app.panel
            .skills
            .entries
            .as_deref()
            .map(skill_commands)
            .unwrap_or_default(),
    );
    Task::perform(
        async move { list_with_skills(agent, &folder, &user_root, &skills) },
        Msg::ChatCommands,
    )
}

/// The read of the active agent's log finished: the chat shows what it holds, or why it could not be read.
pub(super) fn read_done(app: &mut App, session: SessionId, result: Result<LogRead, String>) {
    match result {
        Ok(read) => {
            app.chat.apply_read(session, read.turns, read.todo);
        }
        Err(error) => {
            app.chat.loading = false;
            if app.chat.active_session() == Some(session) {
                app.chat.error = Some(error);
            }
        }
    }
}

/// The composer's text changed.
pub(super) fn draft(app: &mut App, text: String) {
    app.chat.draft = text;
}

/// Picks a slash command from the suggestions: the composer holds it, ready for the rest of the message.
pub(super) fn pick(app: &mut App, name: &str) {
    app.chat.draft = format!("/{name} ");
}

/// Types the composer's text into the active agent and presses Enter once the agent is ready for it.
pub(super) fn send(app: &mut App) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let Some(index) = position(app, session) else {
        app.chat.error = Some("The agent for this chat is gone.".into());
        return Task::none();
    };
    let pane = &app.panes[index];
    if pane.ended() {
        app.chat.error = Some(format!("{} has ended. Switch to another agent.", pane.name));
        return Task::none();
    }
    let kind = pane.kind;
    let Some(bytes) = composer_bytes(&app.chat.draft) else {
        return Task::none();
    };
    app.chat.draft.clear();
    app.chat.error = None;
    app.send(Message::Input { session, bytes });
    submit_later(session, kind)
}

/// Presses Enter in the agent's terminal after its delay; the delay lets the agent take the text as one message.
pub(super) fn submit_later(session: SessionId, kind: Kind) -> Task<Msg> {
    let delay = submit_delay(kind);
    Task::perform(
        async move {
            std::thread::sleep(delay);
            session
        },
        Msg::ChatSubmit,
    )
}

/// The Enter that sends what was typed.
pub(super) fn submit(app: &mut App, session: SessionId) {
    let live = app
        .panes
        .iter()
        .any(|pane| pane.snapshot.session == session && !pane.ended());
    if live {
        app.send(Message::Input {
            session,
            bytes: SUBMIT.to_vec(),
        });
    }
}

/// Starts handing the chat over to another agent pane: its log is read first, to know which part of it is the new stretch.
pub(super) fn begin_switch(app: &mut App, to: SessionId) -> Task<Msg> {
    if app.chat.switching || app.chat.active_session() == Some(to) {
        return Task::none();
    }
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
    app.chat.switching = true;
    let homes = app.locations.sessions.clone();
    Task::perform(
        async move { read_log(homes.as_ref(), request, None) },
        move |result| Msg::ChatSwitched(to, result),
    )
}

/// The target's log is read: the handover is built and typed in, then the chat moves to that agent.
pub(super) fn finish_switch(
    app: &mut App,
    to: SessionId,
    result: Result<LogRead, String>,
) -> Task<Msg> {
    app.chat.switching = false;
    let read = match result {
        Ok(read) => read,
        Err(error) => {
            app.chat.error = Some(format!("The chat could not be handed over: {error}"));
            return Task::none();
        }
    };
    let Some(index) = position(app, to) else {
        return Task::none();
    };
    let (name, kind) = (app.panes[index].name.clone(), app.panes[index].kind);
    let handover = build_handover(app, to, kind);
    let text = match handover_text(app, &handover) {
        Ok(text) => text,
        Err(error) => {
            app.chat.error = Some(format!("Could not hand the chat to {name}: {error}"));
            return Task::none();
        }
    };
    app.chat.switch(
        to,
        kind,
        read.handovers,
        divider_text(kind.label(), &handover),
    );
    app.focused = index;
    app.chat.error = None;
    app.send(Message::Input {
        session: to,
        bytes: composer_bytes(&text).unwrap_or_default(),
    });
    Task::batch([
        submit_later(to, kind),
        read_active(app),
        commands_for_active(app),
    ])
}

fn build_handover(app: &App, to: SessionId, kind: Kind) -> Handover {
    let project = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == to)
        .and_then(|pane| pane.launch.as_ref())
        .and_then(|launch| {
            PathBuf::from(&launch.cwd)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    match app.chat.missed_rows(to) {
        Some(missed) => {
            let mut others: Vec<String> = Vec::new();
            for row in missed
                .iter()
                .filter(|row| row.kind == RowKind::Reply && row.who != kind.label())
            {
                if !others.contains(&row.who) {
                    others.push(row.who.clone());
                }
            }
            catch_up_handover(&missed, &others)
        }
        None => join_handover(&project, &app.chat.rows()),
    }
}

/// The text typed into the agent: the handover itself when it is short, otherwise a line pointing at the file it was written to.
fn handover_text(app: &App, handover: &Handover) -> Result<String, String> {
    if delivery(handover) == Delivery::Inline {
        return Ok(handover.text.clone());
    }
    let name = format!(
        "handover-{}-{}.md",
        app.chat.active_session().map_or(0, |session| session.0),
        now_millis()
    );
    let dir = std::env::temp_dir().join(HANDOVER_DIR);
    let path = write_handover(&dir, &name, &handover.text).map_err(|error| error.to_string())?;
    Ok(pointer_prompt(handover, &path))
}

/// Reads the active agent's log again while the chat is open and its last read is a second old.
pub(super) fn refresh(app: &mut App, now: Instant) -> Task<Msg> {
    if app.layout != Layout::Chat || !app.chat.refresh_due(now) {
        return Task::none();
    }
    read_active(app)
}
