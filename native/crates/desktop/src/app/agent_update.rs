//! `dawsha update-agents`: look, ask by name, then run the commands in a new shell tab.

use std::sync::mpsc::Sender;

use dawsha_cli::Reply;
use iced::Task;

use super::{App, Msg};
use crate::agent_update::{self, Plan, UP_TO_DATE};

/// The update being looked for or asked about.
#[derive(Debug, Default)]
pub struct AgentUpdate {
    /// The command waiting for the answer of the look.
    reply: Option<Sender<Reply>>,
    looking: bool,
    /// The question on screen.
    pub ask: Option<Plan>,
    /// The question is about an install, not an update.
    pub installs: bool,
}

#[derive(Debug, Clone)]
pub enum AgentUpdateMsg {
    Looked(Result<Option<Plan>, String>),
    Confirm,
    Cancel,
}

fn answer(reply: &Sender<Reply>, ok: bool, text: impl Into<String>) {
    let text = text.into();
    let _ = reply.send(if ok {
        crate::cli::success(text)
    } else {
        crate::cli::failure(text)
    });
}

/// Starts the look for a `dawsha update-agents` command.
pub(crate) fn request(app: &mut App, reply: Sender<Reply>) -> Task<Msg> {
    if app.agent_update.looking {
        answer(&reply, false, "Dawsha is already checking the agents.");
        return Task::none();
    }
    app.agent_update.looking = true;
    app.agent_update.reply = Some(reply);
    crate::work::perform(async { agent_update::look() }, |found| {
        Msg::AgentUpdate(AgentUpdateMsg::Looked(found))
    })
}

pub(super) fn update(app: &mut App, message: AgentUpdateMsg) -> Task<Msg> {
    match message {
        AgentUpdateMsg::Looked(found) => {
            app.agent_update.looking = false;
            let reply = app.agent_update.reply.take();
            let (ok, text) = match found {
                Ok(Some(plan)) => {
                    let text = format!("Asked in Dawsha before updating {}.", plan.named());
                    app.agent_update.installs = false;
                    app.agent_update.ask = Some(plan);
                    (true, text)
                }
                Ok(None) => (true, UP_TO_DATE.to_string()),
                Err(why) => (false, why),
            };
            if let Some(reply) = reply {
                answer(&reply, ok, text);
            }
        }
        AgentUpdateMsg::Confirm => {
            if let Some(plan) = app.agent_update.ask.take() {
                if app.agent_update.installs && app.settings_screen.typed.guide.take().is_some() {
                    super::start_flow::guide_closed(app);
                }
                super::launch::spawn_shell_command(app, plan.args);
            }
        }
        AgentUpdateMsg::Cancel => app.agent_update.ask = None,
    }
    Task::none()
}
