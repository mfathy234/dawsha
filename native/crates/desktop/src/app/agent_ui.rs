//! The window's own messages for agent control and Mission access, and keeping what requests read up to date.

use super::agent::{self, pane_gone};
use super::agent_hub::answer_missions;
use super::agent_jobs;
use super::agent_open;
use super::prefs::change_settings;
use super::{update, App, Msg};
use crate::agent_control::approvals::Decision;
use crate::mcp_attach::{self, McpEntry};
use dawsha_cli::{Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::Task;
use std::sync::mpsc::Sender;

/// What can happen around agent control.
#[derive(Debug, Clone)]
pub enum AgentMsg {
    /// The start folder of a `start` command was checked.
    Folder(u64, Result<String, String>),
    /// The person answered a request.
    Decide(u64, Decision),
    Allow(&'static str, bool),
    AskOpen(bool),
    AskPrompt(bool),
    /// Ask before turning agent control on.
    AskTurnOn,
    CancelTurnOn,
    TurnOn,
    TurnOff,
    /// Focus the pane an agent opened.
    ShowOpened(SessionId),
    /// Close the pane an agent opened, asking as for any pane.
    CloseOpened(SessionId),
    DismissOpened,
    /// Let agents in the same project see missions and create drafts.
    MissionAccess(bool),
    /// The MCP server entry was prepared off the window's thread.
    McpReady(Result<McpEntry, String>),
    /// A missions request was answered off the window's thread.
    MissionsAnswered(Sender<Reply>, Reply),
}

pub(super) fn agent_update(app: &mut App, message: AgentMsg) -> Task<Msg> {
    match message {
        AgentMsg::Folder(job, result) => return agent_open::folder_checked(app, job, result),
        AgentMsg::Decide(request, decision) => return agent::decide(app, request, decision),
        AgentMsg::Allow(name, on) => change_settings(app, |s| match name {
            "claude" => s.agent_status.claude = on,
            "codex" => s.agent_status.codex = on,
            _ => s.agent_status.agy = on,
        }),
        AgentMsg::AskOpen(on) => change_settings(app, |s| s.agent_status.ask_open = on),
        AgentMsg::AskPrompt(on) => change_settings(app, |s| s.agent_status.ask_prompt = on),
        AgentMsg::AskTurnOn => app.control.asking_on = true,
        AgentMsg::CancelTurnOn => app.control.asking_on = false,
        AgentMsg::TurnOn => {
            app.control.asking_on = false;
            change_settings(app, |s| s.agent_status.control = true);
        }
        AgentMsg::TurnOff => {
            change_settings(app, |s| s.agent_status.control = false);
            let waiting = agent_jobs::step(app, std::time::Instant::now());
            app.control.broker.reset();
            return waiting;
        }
        AgentMsg::ShowOpened(pane) => {
            app.control.notice = None;
            if let Some(index) = position(app, pane) {
                app.focused = index;
                return update(app, Msg::Sessions(crate::app::sessions::SessionsMsg::Show));
            }
        }
        AgentMsg::CloseOpened(pane) => {
            app.control.notice = None;
            if let Some(index) = position(app, pane) {
                return update(app, Msg::AskClose(index));
            }
        }
        AgentMsg::DismissOpened => app.control.notice = None,
        AgentMsg::MissionAccess(on) => {
            change_settings(app, |s| s.mission_agent_access = on);
            return prepare_mcp(app);
        }
        AgentMsg::McpReady(result) => {
            app.restore.mcp_settled = true;
            match result {
                Ok(entry) => app.mcp_entry = Some(entry),
                Err(error) => app.status = error,
            }
        }
        AgentMsg::MissionsAnswered(reply, answer) => {
            // A command whose terminal is gone has nobody to tell.
            let _ = reply.send(answer);
            app.missions.next_refresh = None;
        }
    }
    Task::none()
}

fn position(app: &App, pane: SessionId) -> Option<usize> {
    app.panes.iter().position(|p| p.snapshot.session == pane)
}

/// Writes the MCP server entry new agent panes are started with, when Mission access is on.
pub fn prepare_mcp(app: &App) -> Task<Msg> {
    if !app.settings.mission_agent_access {
        return Task::none();
    }
    crate::work::perform(
        async {
            let program = std::env::current_exe()
                .map_err(|error| format!("Could not find Dawsha's own folder: {error}"))?
                .with_file_name(if cfg!(windows) {
                    "dawsha.exe"
                } else {
                    "dawsha"
                });
            mcp_attach::prepare(&dawsha_supervisor::paths::data_dir(), program)
        },
        |result| Msg::Agent(AgentMsg::McpReady(result)),
    )
}

/// Copies what a request reads from the window, so turning access off or removing a project takes effect at once.
pub(super) fn sync_hub(app: &App) {
    super::http::agents::sync(app);
    let mut shared = app.agents.host.lock();
    shared.access = app.settings.mission_agent_access;
    shared.projects = app.settings.recent_folders.clone();
    shared.engine = app.missions.engine.clone();
}

/// `dawsha missions list|status|draft`: answered off the window's thread by the bridge, which checks the pane itself.
pub(crate) fn missions_request(app: &mut App, request: Request, reply: Sender<Reply>) -> Task<Msg> {
    sync_hub(app);
    let lacks = request
        .pane
        .as_ref()
        .is_some_and(|pane| app.agents.host.lock().panes.lacks_secret(&pane.id));
    if lacks {
        let _ = reply.send(Reply {
            ok: false,
            exit: 1,
            out: crate::pane_secrets::NO_SECRET.to_string(),
        });
        return Task::none();
    }
    let bridge = app.agents.bridge.clone();
    crate::work::perform(
        async move { answer_missions(&bridge, request) },
        move |answer| Msg::Agent(AgentMsg::MissionsAnswered(reply.clone(), answer)),
    )
}

/// A message from the supervisor, seen before the panes change.
pub(super) fn observe(app: &mut App, message: &Message) {
    app.agents.host.lock().panes.observe(message);
    match message {
        Message::Exit { session, .. } => pane_gone(app, *session),
        Message::Tail { request, text } => agent_jobs::tail(app, *request, text),
        Message::Bye => {
            app.agents.host.lock().panes.clear();
            app.http_agents.hub.close_all();
            super::db::agents::forget_sessions(app);
        }
        _ => {}
    }
}
