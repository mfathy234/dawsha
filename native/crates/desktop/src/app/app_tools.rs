//! The window's side of `dawsha-app`. Who calls is proven by the pane's secret, and a caller only ever sees the project
//! its folder belongs to. Nothing here releases, switches an agent, deletes or approves: that is the person's click.

#![allow(dead_code)] // Until every feature is joined.

mod away;
mod cleanup;
mod compare;
mod cost;
mod limits;
mod release;

pub(super) use release::{answer as release_answer, status_of as release_status_of};

use super::{notebook_links, session_tools, App, Msg};
use crate::mcp_attach;
use crate::pane::Kind;
use dawsha_cli::app_mcp::TOOLS;
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use iced::Task;
use serde_json::Value;
use std::sync::mpsc::Sender;

const HOW: &str = "Use the tools of the dawsha-app MCP server.";
const TOOL_OFF: &str = "This tool is off. The person can turn it on under MCP in Dawsha.";
const OF_A_RUN: &str = "A session of a run does not have these tools.";
const NO_PROJECT: &str = "This session is not in one of the projects added to Dawsha.";

/// Who asks: the session and the added project its folder belongs to.
pub(super) struct Caller {
    pub session: SessionId,
    pub project: String,
}

/// What a tool does with a request.
pub(super) enum Answer {
    /// The reply is ready.
    Now(Result<Value, String>),
    /// The reply is ready and something has to be saved.
    With(Value, Task<Msg>),
    /// The task answers through the reply channel it was given, with [`session_tools::answer`].
    Later(Task<Msg>),
}

/// The arguments a new pane gets for the server. A session of a run gets none.
pub(super) fn launch_args(app: &App, kind: Kind, extra: &[String]) -> Vec<String> {
    let of_a_run = extra.iter().any(|arg| mcp_attach::is_of_a_run(arg));
    match &app.session_tools.entries {
        Some(entries) if app.settings.app_tools.any() && !of_a_run => {
            mcp_attach::app_args(&entries.app, kind)
        }
        _ => Vec::new(),
    }
}

fn caller(app: &App, session: SessionId, agent: &str, tool: &str) -> Result<Caller, String> {
    let at = TOOLS.iter().position(|name| *name == tool).ok_or(HOW)?;
    if !matches!(
        notebook_links::kind_of(agent),
        Some(Kind::Claude | Kind::Codex)
    ) {
        return Err(HOW.into());
    }
    if app.orchestrator.run_of(session).is_some() {
        return Err(OF_A_RUN.into());
    }
    if !app.settings.app_tools.tool(at) {
        return Err(TOOL_OFF.into());
    }
    let project = notebook_links::pane_project(app, session)
        .and_then(|folder| {
            super::orch_inbox::added_project(&app.settings.project_folders(), &folder)
        })
        .ok_or(NO_PROJECT)?;
    Ok(Caller { session, project })
}

/// Answers one `app` request of an authenticated agent pane.
pub(super) fn request(
    app: &mut App,
    words: &[&str],
    session: SessionId,
    agent: &str,
    reply: &Sender<Reply>,
) -> Task<Msg> {
    let tool = words.first().copied().unwrap_or_default();
    let input: Value = words
        .get(1)
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    let answer = match caller(app, session, agent, tool) {
        Err(why) => Answer::Now(Err(why)),
        Ok(caller) => match tool {
            "cost_report" => cost::request(app, &caller, &input, reply),
            "release_status" | "release_draft" => {
                release::request(app, &caller, tool, &input, reply)
            }
            "limits_order" | "limits_suggest" => limits::request(app, &caller, tool, &input, reply),
            "cleanup_list" | "cleanup_suggest" => {
                cleanup::request(app, &caller, tool, &input, reply)
            }
            "mockup_suggest" | "mockup_compare" => {
                compare::request(app, &caller, tool, &input, reply)
            }
            "away_summary" => away::request(app, &caller, reply),
            _ => Answer::Now(Err(HOW.into())),
        },
    };
    match answer {
        Answer::Now(result) => {
            session_tools::answer(app, reply, result);
            Task::none()
        }
        Answer::With(value, saved) => {
            session_tools::answer(app, reply, Ok(value));
            saved
        }
        Answer::Later(task) => task,
    }
}
