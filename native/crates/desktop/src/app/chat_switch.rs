//! One chat, any model. A message for a model that is not answering is held until that agent can take it, then typed in
//! once, with what it missed. The agents of a chat are hidden tabs of one pane.

use super::session::request_for;
use super::{position, App, Msg};
use crate::chat::ChatAttachment;
use crate::chat_compose::{detect_terminal_menu, read_ask, screen_tail, SCREEN_ROWS};
use crate::chat_handover::{delivery, divider_text, prompt, write_handover, Delivery, Handover};
use crate::chat_log::{read_log, LogRead};
use crate::model_list::{
    as_set, asked_once, full_name, kind_of, maker_of, must_change, prepare_local, short_name,
    Choice, Outgoing, Stage, START_WAIT,
};
use crate::pane::{Kind, Pane};
use crate::services::now_millis;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_models::{start_args, Maker, Model};
use dawsha_status::rules::RuleState;
use iced::Task;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The folder handover files are written to.
pub(super) const HANDOVER_DIR: &str = "dawsha-relay";
/// How long an agent is left alone after a command or a start before the message goes in.
const SETTLE: Duration = Duration::from_secs(2);

mod agents;
mod deliver;
mod join;

#[cfg(test)]
pub(in crate::app) use agents::capped_chat;
use agents::*;
pub(crate) use agents::{chosen, current, members};
pub(super) use agents::{elsewhere, sync};
use deliver::*;
pub(super) use deliver::{finish, written};
use join::*;
pub(super) use join::{arrived, loaded, renamed};

#[derive(Debug, Clone)]
pub enum SwitchMsg {
    /// A model was picked in the list; nothing happens until the next message.
    Choose(Model),
    Effort(String),
    /// Takes the waiting message back and stays on the agent that answers.
    Cancel,
    StopAndStart,
    /// Shows the terminal of the agent that is being started.
    ShowJoining,
    /// A model picked on the limit card: the kept message goes to it.
    Continue(Model),
}

/// A session that was started or restarted for a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joining {
    pub owner: SessionId,
    pub replace: Option<SessionId>,
    /// Never with full access: the chat was handed on at a usage limit.
    pub capped: bool,
}

pub(super) fn update(app: &mut App, message: SwitchMsg) -> Task<Msg> {
    match message {
        SwitchMsg::Choose(model) => choose(app, model),
        SwitchMsg::Effort(effort) => {
            let mut choice = chosen(app);
            choice.effort = Some(effort);
            app.chat.compose.menu = None;
            app.chat.choice = Some(choice);
        }
        SwitchMsg::Cancel => {
            app.chat.choice = None;
            give_back(app, None);
        }
        SwitchMsg::StopAndStart => return super::chat_view::interrupt(app),
        SwitchMsg::ShowJoining => {
            if let Some(Outgoing {
                stage:
                    Stage::Starting {
                        session: Some(joining),
                        ..
                    },
                ..
            }) = app.chat.next
            {
                app.chat.peek = Some(joining);
                super::chat_panes::show_terminal(app, joining);
            }
        }
        SwitchMsg::Continue(model) => return carry_on(app, model),
    }
    Task::none()
}

fn choose(app: &mut App, model: Model) {
    app.chat.compose.menu = None;
    app.chat.picker = None;
    app.chat.compose.preview = None;
    let effort = chosen(app)
        .effort
        .filter(|effort| model.efforts.contains(effort));
    let choice = Choice { model, effort };
    if let Some(next) = app.chat.next.as_mut() {
        if next.stage == Stage::Waiting && !next.once {
            next.to = choice.clone();
            next.prepared = false;
            next.same = false;
        }
    }
    super::chat_memory::remember_model(app, &choice.model);
    app.chat.choice = Some(choice);
}

/// Holds a message for another model. A second one for the same model joins it; one for any other stays in the box.
pub(super) fn hold(
    app: &mut App,
    (to, once): (Choice, bool),
    text: String,
    draft: String,
    attachments: Vec<ChatAttachment>,
    resend: bool,
) -> Task<Msg> {
    let waiting = app.chat.next.as_ref();
    if let Some(next) =
        waiting.filter(|next| next.once != once || must_change(&to.model, &next.to.model))
    {
        app.chat.error = Some(format!(
            "A message for {} is still waiting. Send this one after it, or cancel that one.",
            short_name(&next.to.model)
        ));
        app.chat.set_draft(&draft);
        app.chat.attachments.extend(attachments);
        return Task::none();
    }
    if once && app.chat.choice.is_none() {
        // So the message after this one comes back.
        app.chat.choice = Some(chosen(app));
    }
    match app.chat.next.as_mut() {
        Some(next) => {
            next.text = format!("{}\n\n{text}", next.text);
            next.draft = format!("{}\n\n{draft}", next.draft);
            next.attachments.extend(attachments);
            next.resend &= resend;
        }
        None => {
            app.chat.next = Some(Outgoing {
                to,
                once,
                text,
                draft,
                attachments,
                resend,
                prepared: false,
                same: false,
                stage: Stage::Waiting,
            });
        }
    }
    advance(app)
}

/// Puts the waiting message back in the box, with why when something went wrong.
fn give_back(app: &mut App, why: Option<String>) {
    app.chat.switching = false;
    app.chat.switch_request = app.chat.switch_request.saturating_add(1);
    if let Some(next) = app.chat.next.take() {
        let typed = app.chat.draft.clone();
        if typed.trim().is_empty() {
            app.chat.set_draft(&next.draft);
        } else if !next.draft.trim().is_empty() {
            app.chat.set_draft(&format!("{}\n\n{typed}", next.draft));
        }
        app.chat.attachments.extend(next.attachments);
    }
    if why.is_some() {
        app.chat.error = why;
    }
}

/// Moves the waiting message on as far as it can go now.
pub(super) fn advance(app: &mut App) -> Task<Msg> {
    let Some(next) = app.chat.next.as_ref() else {
        return Task::none();
    };
    let (to, stage) = (next.to.clone(), next.stage);
    match stage {
        Stage::Waiting => begin(app, to),
        Stage::Starting { session, since } => starting(app, to, session, since),
        Stage::Loading | Stage::Handing(_) => Task::none(),
    }
}

fn set_stage(app: &mut App, stage: Stage) {
    if let Some(next) = app.chat.next.as_mut() {
        next.stage = stage;
    }
}

fn starting_stage(session: Option<SessionId>) -> Stage {
    Stage::Starting {
        session,
        since: Instant::now(),
    }
}

/// Finds or starts the agent for `to` once nobody in the chat is working.
fn begin(app: &mut App, to: Choice) -> Task<Msg> {
    let Some(active) = app.chat.active_session() else {
        return Task::none();
    };
    let queued = app.chat.compose.pending.iter().any(|item| {
        item.session == active && item.send_at.is_none() && pane_at(app, active).is_some()
    });
    if busy(app) || queued {
        return Task::none();
    }
    name_last(app);
    let maker = to.model.maker;
    let member = members(app).into_iter().rev().find(|session| {
        pane_at(app, *session).is_some_and(|p| !p.ended() && maker_of(p.kind, p.local) == maker)
    });
    let Some(member) = member else {
        if let Some(load) = load(app, &to) {
            return load;
        }
        join(app, to, active);
        return Task::none();
    };
    // One that may have more access than the chat is allowed is started again without it.
    let wide = capped_chat(app) && pane_at(app, member).is_some_and(|p| !p.capped);
    let changes = differs(&to, &current(app, member)) || wide;
    if to.model.local.is_some() {
        // The server frees an idle model, and by itself would load it again with too small a window.
        if let Some(load) = load(app, &to) {
            return load;
        }
    }
    if changes {
        restart(app, to, member);
        return Task::none();
    }
    if let Some(next) = app.chat.next.as_mut() {
        next.same = member == active && !changes;
    }
    set_stage(
        app,
        Stage::Starting {
            session: Some(member),
            // Nothing is being started, so it can take the message at once.
            since: Instant::now() - SETTLE,
        },
    );
    advance(app)
}

/// Hands the chat of `session` to `model` with `words` as the next message, the way the model list does.
pub(super) fn hand_on(app: &mut App, session: SessionId, model: Model, words: &str) -> Task<Msg> {
    app.chat.select(Some(session));
    choose(app, model);
    let to = (chosen(app), false);
    hold(
        app,
        to,
        words.to_owned(),
        words.to_owned(),
        Vec::new(),
        false,
    )
}

/// The message a limit stopped goes to `model`.
fn carry_on(app: &mut App, model: Model) -> Task<Msg> {
    choose(app, model);
    let Some(active) = app.chat.active_session() else {
        return Task::none();
    };
    if !app.chat.draft.trim().is_empty() || !app.chat.attachments.is_empty() {
        return super::chat::send(app);
    }
    let to = (chosen(app), false);
    let queued = app
        .chat
        .compose
        .pending
        .iter()
        .position(|item| item.session == active);
    if let Some(at) = queued {
        let text = app.chat.compose.pending.remove(at).text;
        return hold(app, to, text.clone(), text, Vec::new(), false);
    }
    match app.chat.stopped_message() {
        Some(text) => hold(app, to, text.clone(), text, Vec::new(), true),
        None => Task::none(),
    }
}
