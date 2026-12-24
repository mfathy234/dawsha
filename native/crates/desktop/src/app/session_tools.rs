//! `dawsha plan ...` and `dawsha checks ...`: what the `dawsha-plan` and `dawsha-checks` MCP servers ask for. A pane acts on
//! its own session only, proven by its secret, and a switch turned off refuses at once.

use super::{prefs::change_settings, turns, App, Msg};
use crate::chat_log::PlanLine;
use crate::home_todos as todos;
use crate::mcp_attach::{self, McpEntry};
use crate::pane::Kind;
use dawsha_chat::todo::Progress;
use dawsha_cli::session_mcp::{STATUSES, STEPS_MAX, TEXT_MAX};
use dawsha_cli::{Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_turns::checks::CheckStatus;
use dawsha_turns::runner::PlannedCheck;
use iced::Task;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::mpsc::Sender;

/// The most characters of one check's output an agent reads.
const OUTPUT_MAX: usize = 4_000;
const HOW: &str = "Use the tools of the dawsha-plan and dawsha-checks MCP servers.";

/// A plan an agent set itself, and the to-do list its log held then. A newer list in the log takes over again.
#[derive(Debug, Clone)]
struct AgentPlan {
    steps: Vec<PlanLine>,
    log: Vec<PlanLine>,
}

/// The servers new agent panes start with, and the plans agents set.
#[derive(Debug, Default)]
pub struct SessionTools {
    /// The plan server and the checks server, once their files are written.
    pub entries: Option<(McpEntry, McpEntry)>,
    /// Whether writing them has finished or failed.
    pub settled: bool,
    plans: HashMap<SessionId, AgentPlan>,
}

/// What happens to the servers and to a check run an agent asked for.
#[derive(Debug, Clone)]
pub enum SessionToolMsg {
    PlanAccess(bool),
    ChecksAccess(bool),
    Ready(Result<(McpEntry, McpEntry), String>),
    Planned(SessionId, Result<Vec<PlannedCheck>, String>, Sender<Reply>),
}

/// Writes the entries of both servers.
pub fn prepare() -> Task<Msg> {
    crate::work::perform(
        async {
            let program = std::env::current_exe()
                .map_err(|error| format!("Could not find Dawsha's own folder: {error}"))?
                .with_file_name(if cfg!(windows) {
                    "dawsha.exe"
                } else {
                    "dawsha"
                });
            mcp_attach::prepare_session(&dawsha_supervisor::paths::data_dir(), program)
        },
        |result| Msg::SessionTools(SessionToolMsg::Ready(result)),
    )
}

/// The extra start arguments of an agent pane.
pub(super) fn start_args(app: &App, kind: Kind) -> Vec<String> {
    let Some((plan, checks)) = &app.session_tools.entries else {
        return Vec::new();
    };
    let access = app.settings.session_tools;
    let mut args = Vec::new();
    if access.plan {
        args.extend(mcp_attach::plan_args(plan, kind));
    }
    if access.checks {
        args.extend(mcp_attach::checks_args(checks, kind));
    }
    args
}

pub(super) fn update(app: &mut App, message: SessionToolMsg) -> Task<Msg> {
    match message {
        SessionToolMsg::PlanAccess(on) => change_settings(app, |s| s.session_tools.plan = on),
        SessionToolMsg::ChecksAccess(on) => change_settings(app, |s| s.session_tools.checks = on),
        SessionToolMsg::Ready(result) => {
            app.session_tools.settled = true;
            match result {
                Ok(entries) => app.session_tools.entries = Some(entries),
                Err(error) => app.status = error,
            }
        }
        SessionToolMsg::Planned(session, planned, reply) => {
            // The switch or the pane may have gone while the commands were read.
            let started = if !app.settings.session_tools.checks {
                Err(OFF_CHECKS.to_string())
            } else {
                planned.and_then(|planned| turns::start_agent_checks(app, session, planned))
            };
            answer(
                app,
                &reply,
                started.map(
                    |()| json!({ "started": true, "next": "Read the results with checks_get." }),
                ),
            );
        }
    }
    Task::none()
}

const OFF_PLAN: &str = "The plan tools are off. The person can turn them on under MCP in Dawsha.";
const OFF_CHECKS: &str =
    "The checks tools are off. The person can turn them on under MCP in Dawsha.";

fn answer(app: &App, reply: &Sender<Reply>, result: Result<Value, String>) {
    let ok = result.is_ok();
    let text = match result {
        Ok(value) => json!({ "ok": true, "result": value }),
        Err(message) => json!({ "ok": false, "error": { "message": message } }),
    }
    .to_string();
    let out = app.agents.host.lock().panes.redact(&text);
    // A command whose terminal is gone has nobody to tell.
    let _ = reply.send(Reply {
        ok,
        exit: i32::from(!ok),
        out,
    });
}

/// Answers one request on the window's thread; only planning a check run leaves it.
pub(crate) fn request(app: &mut App, request: Request, reply: Sender<Reply>) -> Task<Msg> {
    let caller = request.pane.as_ref().and_then(|pane| {
        let host = app.agents.host.lock();
        host.panes
            .authenticate(&pane.id, &pane.token)
            .filter(|identity| identity.agent != "shell")
            .map(|identity| (identity.session, identity.cwd))
    });
    let Some((session, folder)) = caller else {
        answer(
            app,
            &reply,
            Err("Run this from an agent pane Dawsha started.".into()),
        );
        return Task::none();
    };
    let words: Vec<&str> = request.args.iter().map(String::as_str).collect();
    let access = app.settings.session_tools;
    let result = match words.as_slice() {
        ["plan", ..] if !access.plan => Err(OFF_PLAN.into()),
        ["checks", ..] if !access.checks => Err(OFF_CHECKS.into()),
        ["plan", "get"] => Ok(plan_json(app, session)),
        ["plan", "set", steps] => read_steps(steps).map(|steps| set_plan(app, session, steps)),
        ["plan", "step", number, status] => step(app, session, number, status),
        ["plan", "todos"] => Ok(todos_json(app, &folder)),
        ["plan", "todo-add", text] => add_todo(app, text, &folder),
        ["plan", "todo-check", id, done] => check_todo(app, id, *done == "true", &folder),
        ["checks", "get", output] => Ok(checks_json(app, session, *output == "true")),
        ["checks", "run"] => match turns::agent_checks(app, session, &reply) {
            Ok(task) => return task,
            Err(error) => Err(error),
        },
        _ => Err(HOW.into()),
    };
    answer(app, &reply, result);
    Task::none()
}

fn read_steps(text: &str) -> Result<Vec<PlanLine>, String> {
    let wrong = || format!("Give 1 to {STEPS_MAX} steps, each with a text and a status.");
    let value: Value = serde_json::from_str(text).map_err(|_| wrong())?;
    let steps = value
        .as_array()
        .filter(|steps| (1..=STEPS_MAX).contains(&steps.len()))
        .ok_or_else(wrong)?;
    steps
        .iter()
        .map(|step| {
            let label = step["text"].as_str().and_then(clean).ok_or_else(wrong)?;
            let status = step["status"]
                .as_str()
                .filter(|status| STATUSES.contains(status))
                .ok_or_else(wrong)?;
            Ok(PlanLine {
                label,
                status: status.to_string(),
                active: None,
            })
        })
        .collect()
}

fn clean(text: &str) -> Option<String> {
    let text = text.trim();
    let fits =
        !text.is_empty() && text.chars().count() <= TEXT_MAX && !text.chars().any(char::is_control);
    fits.then(|| text.to_string())
}

fn plan_json(app: &App, session: SessionId) -> Value {
    let steps: Vec<Value> = app
        .todo_plans
        .get(&session)
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(at, step)| json!({ "step": at + 1, "text": step.label, "status": step.status }))
        .collect();
    json!({ "steps": steps })
}

fn set_plan(app: &mut App, session: SessionId, steps: Vec<PlanLine>) -> Value {
    let log = match app.session_tools.plans.get(&session) {
        Some(held) => held.log.clone(),
        None => app.todo_plans.get(&session).cloned().unwrap_or_default(),
    };
    app.todo_feed.insert(session, progress_of(&steps));
    app.todo_plans.insert(session, steps.clone());
    app.session_tools
        .plans
        .insert(session, AgentPlan { steps, log });
    plan_json(app, session)
}

fn step(app: &mut App, session: SessionId, number: &str, status: &str) -> Result<Value, String> {
    let steps = app.todo_plans.get(&session).cloned().unwrap_or_default();
    let at = number
        .parse::<usize>()
        .ok()
        .filter(|number| (1..=steps.len()).contains(number))
        .ok_or("No such step. Read the plan with plan_get.")?
        - 1;
    if !STATUSES.contains(&status) {
        return Err(HOW.into());
    }
    let steps = steps
        .into_iter()
        .enumerate()
        .map(|(index, step)| PlanLine {
            status: if index == at {
                status.to_string()
            } else {
                step.status
            },
            ..step
        })
        .collect();
    Ok(set_plan(app, session, steps))
}

fn progress_of(steps: &[PlanLine]) -> Progress {
    let current = steps
        .iter()
        .find(|step| step.status == "in_progress")
        .or_else(|| steps.iter().find(|step| step.status != "completed"));
    Progress {
        done: steps.iter().filter(|s| s.status == "completed").count(),
        total: steps.len(),
        current: current.map(|step| step.label.clone()).unwrap_or_default(),
    }
}

/// One session's row of a to-do scan.
pub(super) type FeedRow = (SessionId, Option<Progress>, Vec<PlanLine>);

/// Puts the plans agents set over what their logs say, unless the log holds a newer list.
pub(super) fn over_logs(app: &mut App, rows: Vec<FeedRow>) -> Vec<FeedRow> {
    let live: Vec<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    let plans = &mut app.session_tools.plans;
    plans.retain(|session, held| {
        live.contains(session)
            && !rows
                .iter()
                .any(|(id, _, log)| id == session && !log.is_empty() && *log != held.log)
    });
    let (kept, _): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .partition(|(session, ..)| !plans.contains_key(session));
    let set = plans
        .iter()
        .map(|(session, held)| (*session, Some(progress_of(&held.steps)), held.steps.clone()));
    kept.into_iter().chain(set).collect()
}

/// A pane sees the to-dos of its own project and the ones without a project.
fn is_for(todo: &todos::HomeTodo, folder: &str) -> bool {
    todo.project
        .as_deref()
        .is_none_or(|project| project.eq_ignore_ascii_case(folder))
}

fn todos_json(app: &App, folder: &str) -> Value {
    let items: Vec<Value> = app
        .settings
        .home_todos
        .iter()
        .filter(|todo| is_for(todo, folder))
        .map(|todo| {
            json!({ "id": todo.id, "text": todo.text, "done": todo.done, "project": todo.project })
        })
        .collect();
    json!({ "todos": items })
}

fn add_todo(app: &mut App, text: &str, folder: &str) -> Result<Value, String> {
    let text = clean(text).ok_or(HOW)?;
    let project = app
        .settings
        .recent_folders
        .iter()
        .find(|known| known.eq_ignore_ascii_case(folder))
        .cloned();
    let now = chrono::Utc::now().timestamp_millis();
    let next = todos::added(&app.settings.home_todos, &text, project, now);
    if next.len() <= app.settings.home_todos.len() {
        return Err("The to-do list is full. The person can clear finished ones on Home.".into());
    }
    change_settings(app, |settings| settings.home_todos = next);
    Ok(todos_json(app, folder))
}

fn check_todo(app: &mut App, id: &str, done: bool, folder: &str) -> Result<Value, String> {
    let held = app
        .settings
        .home_todos
        .iter()
        .find(|todo| todo.id == id && is_for(todo, folder));
    let was = held
        .map(|todo| todo.done)
        .ok_or("No such to-do. Read them with todos_list.")?;
    if was != done {
        change_settings(app, |settings| {
            settings.home_todos = todos::toggled(&settings.home_todos, id);
        });
    }
    Ok(todos_json(app, folder))
}

fn checks_json(app: &App, session: SessionId, output: bool) -> Value {
    let held = app
        .turns
        .latest_checks
        .get(&session)
        .and_then(|key| app.turns.cards.get(key))
        .and_then(|card| card.checks.as_ref());
    let Some(checks) = held else {
        return json!({ "state": "none", "checks": [] });
    };
    let rows: Vec<Value> = checks
        .results
        .iter()
        .map(|result| {
            let failed = result.status == CheckStatus::Failed;
            let status = match result.status {
                CheckStatus::Queued => "queued",
                CheckStatus::Running => "running",
                CheckStatus::Passed => "passed",
                CheckStatus::Failed => "failed",
            };
            let mut row = json!({
                "check": result.display,
                "status": status,
                "exitCode": result.exit_code,
                "seconds": result.seconds,
                "counts": result.counts,
                "excerpt": result.excerpt,
            });
            if output && failed {
                let from = result.output.chars().count().saturating_sub(OUTPUT_MAX);
                row["output"] = result.output.chars().skip(from).collect::<String>().into();
            }
            row
        })
        .collect();
    let state = if turns::finished(checks) {
        "finished"
    } else {
        "running"
    };
    json!({ "state": state, "checks": rows })
}
