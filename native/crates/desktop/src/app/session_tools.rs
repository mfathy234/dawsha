//! `dawsha plan ...` and `dawsha checks ...`: what the `dawsha-plan` and `dawsha-checks` MCP servers ask for. A pane acts on
//! its own session only, proven by its secret, and a switch turned off refuses at once.

use super::{prefs::change_settings, turns, App, Msg};
use crate::chat_log::PlanLine;
use crate::home_todos as todos;
use crate::mcp_attach::{self, SessionEntries};
use crate::pane::Kind;
use crate::settings::DbGrant;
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
const HOW: &str =
    "Use the tools of the dawsha-plan, dawsha-checks, dawsha-notes, dawsha-db and dawsha-knowledge MCP servers.";

/// A plan an agent set itself, and the to-do list its log held then. A newer list in the log takes over again.
#[derive(Debug, Clone)]
struct AgentPlan {
    steps: Vec<PlanLine>,
    log: Vec<PlanLine>,
}

/// The servers new agent panes start with, and the plans agents set.
#[derive(Debug, Default)]
pub struct SessionTools {
    /// The plan, checks, notes, database and facts servers, once their files are written.
    pub entries: Option<SessionEntries>,
    /// Whether writing them has finished or failed.
    pub settled: bool,
    plans: HashMap<SessionId, AgentPlan>,
    /// The database permission whose removal is being confirmed.
    pub forgetting: Option<DbGrant>,
}

/// What happens to the servers and to a check run an agent asked for.
#[derive(Debug, Clone)]
pub enum SessionToolMsg {
    PlanAccess(bool),
    ChecksAccess(bool),
    /// Switch one tool of `dawsha-notes`, by its place in the list.
    NotesAccess(usize, bool),
    /// Switch one tool of `dawsha-db`, by its place in the list.
    DbAccess(usize, bool),
    /// Switch `dawsha-factory` for one project's folder.
    FactoryProject(String, bool),
    /// Switch one tool of `dawsha-factory`, by its place in the list.
    FactoryAccess(usize, bool),
    /// Switch one tool of `dawsha-app`, by its place in the list.
    AppAccess(usize, bool),
    /// Ask before taking back an "Always" permission, or close that question.
    DbForgetAsk(Option<DbGrant>),
    DbForget(DbGrant),
    /// Lets a refused session be asked about a connection again.
    DbAskAgain(SessionId, String),
    Ready(Box<Result<SessionEntries, String>>),
    Planned(SessionId, Result<Vec<PlannedCheck>, String>, Sender<Reply>),
}

/// Writes the entries of the servers.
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
        |result| Msg::SessionTools(SessionToolMsg::Ready(Box::new(result))),
    )
}

/// The extra start arguments of an agent pane.
pub(super) fn start_args(app: &App, kind: Kind) -> Vec<String> {
    let Some(entries) = &app.session_tools.entries else {
        return Vec::new();
    };
    let access = app.settings.session_tools;
    let mut args = Vec::new();
    if access.plan {
        args.extend(mcp_attach::plan_args(&entries.plan, kind));
    }
    if access.checks {
        args.extend(mcp_attach::checks_args(&entries.checks, kind));
    }
    if access.any_notes() {
        args.extend(mcp_attach::notes_args(&entries.notes, kind));
    }
    if access.any_db() {
        args.extend(mcp_attach::db_args(&entries.db, kind));
    }
    args
}

pub(super) fn update(app: &mut App, message: SessionToolMsg) -> Task<Msg> {
    match message {
        SessionToolMsg::PlanAccess(on) => change_settings(app, |s| s.session_tools.plan = on),
        SessionToolMsg::ChecksAccess(on) => change_settings(app, |s| s.session_tools.checks = on),
        SessionToolMsg::NotesAccess(tool, on) => change_settings(app, |s| {
            s.session_tools = s.session_tools.with_note_tool(tool, on);
        }),
        SessionToolMsg::DbAccess(tool, on) => change_settings(app, |s| {
            s.session_tools = s.session_tools.with_db_tool(tool, on);
        }),
        SessionToolMsg::FactoryProject(folder, on) => change_settings(app, |s| {
            s.factory_tools = s.factory_tools.with_project(&folder, on);
        }),
        SessionToolMsg::FactoryAccess(tool, on) => change_settings(app, |s| {
            s.factory_tools = s.factory_tools.with_tool(tool, on);
        }),
        SessionToolMsg::AppAccess(tool, on) => change_settings(app, |s| {
            s.app_tools = s.app_tools.with_tool(tool, on);
        }),
        SessionToolMsg::DbAskAgain(session, connection) => {
            app.db.agents.ask_again(session, &connection);
        }
        SessionToolMsg::DbForgetAsk(grant) => app.session_tools.forgetting = grant,
        SessionToolMsg::DbForget(grant) => {
            app.session_tools.forgetting = None;
            app.db.agents.take_back(&grant.connection);
            change_settings(app, |s| s.db_grants.retain(|held| *held != grant));
        }
        SessionToolMsg::Ready(result) => {
            app.session_tools.settled = true;
            match *result {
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

pub(crate) fn answer(app: &App, reply: &Sender<Reply>, result: Result<Value, String>) {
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
            .map(|identity| (identity.session, identity.agent))
    });
    let Some((session, agent)) = caller else {
        answer(
            app,
            &reply,
            Err("Run this from an agent pane Dawsha started.".into()),
        );
        return Task::none();
    };
    let words: Vec<&str> = request.args.iter().map(String::as_str).collect();
    let access = app.settings.session_tools;
    let folder = super::notebook_links::pane_project(app, session).unwrap_or_default();
    if let ["knowledge", rest @ ..] = words.as_slice() {
        return super::knowledge_agents::request(app, rest, session, agent, reply);
    }
    if let ["factory", rest @ ..] = words.as_slice() {
        return super::factory_agents::request(app, rest, session, agent, &reply);
    }
    if let ["app", rest @ ..] = words.as_slice() {
        return super::app_tools::request(app, rest, session, agent, &reply);
    }
    if let ["notes", rest @ ..] = words.as_slice() {
        let (result, saved) = super::notebook_agents::request(app, rest, session, &folder, agent);
        answer(app, &reply, result);
        return saved;
    }
    if let ["db", rest @ ..] = words.as_slice() {
        let own = super::notebook_links::pane_folder(app, session).unwrap_or_default();
        return super::db::agents::request(app, rest, session, &own, agent, reply);
    }
    let result = match words.as_slice() {
        ["plan", ..] if !access.plan => Err(OFF_PLAN.into()),
        ["checks", ..] if !access.checks => Err(OFF_CHECKS.into()),
        ["plan", "get"] => Ok(plan_json(app, session)),
        ["plan", "set", steps] => read_steps(steps).map(|steps| set_plan(app, session, steps)),
        ["plan", "step", number, status] => step(app, session, number, status),
        ["plan", "todos"] => Ok(todos_json(app, &folder)),
        ["plan", "todo-add", text] => {
            let (result, saved) = add_todo(app, text, agent, &folder);
            answer(app, &reply, result);
            return saved;
        }
        ["plan", "todo-check", id, done] => {
            let (result, saved) = check_todo(app, id, *done == "true", &folder);
            answer(app, &reply, result);
            return saved;
        }
        ["checks", "get", output] => Ok(with_comments(
            app,
            session,
            checks_json(app, session, *output == "true"),
        )),
        ["checks", "start"] => Ok(json!({ "instructions": turns::tried_told(app, session) })),
        ["checks", "show", shown] => match turns::show_tried(app, session, shown, &reply) {
            Ok(task) => return task,
            Err(error) => Err(error),
        },
        ["checks", "run"] => match turns::agent_checks(app, session, &reply) {
            Ok(task) => return task,
            Err(error) => Err(error),
        },
        _ => Err(HOW.into()),
    };
    answer(app, &reply, result);
    Task::none()
}

/// Adds what the person wrote on pictures of what was tried, when they did.
fn with_comments(app: &App, session: SessionId, mut checks: Value) -> Value {
    let sent: Vec<Value> = app
        .turns
        .tries
        .of(session)
        .iter()
        .filter(|tried| !tried.asked.is_empty())
        .map(|tried| json!({ "title": tried.title, "comments": crate::markup::listed(&tried.asked) }))
        .collect();
    if !sent.is_empty() {
        checks["sent_comments"] = sent.into();
    }
    checks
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

/// A pane sees the tasks of its own project and the ones without a project, never a hidden one.
fn is_for(todo: &todos::HomeTodo, folder: &str) -> bool {
    !todo.note && crate::notebook::visible_to(todo, folder)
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

type Changed = (Result<Value, String>, Task<Msg>);

fn add_todo(app: &mut App, text: &str, agent: &str, folder: &str) -> Changed {
    let Some(text) = clean(text) else {
        return (Err(HOW.into()), Task::none());
    };
    let item = todos::HomeTodo {
        text,
        project: Some(folder.to_string()).filter(|folder| !folder.is_empty()),
        author: Some(super::notebook_agents::author(agent).to_string()),
        created_at: chrono::Utc::now().timestamp_millis(),
        ..todos::HomeTodo::default()
    };
    let next = todos::put(&app.settings.home_todos, item);
    if next.len() <= app.settings.home_todos.len() {
        let full = "The to-do list is full. The person can clear finished ones on Home.";
        return (Err(full.into()), Task::none());
    }
    let saved = super::notebook::commit(app, next);
    (Ok(todos_json(app, folder)), saved)
}

fn check_todo(app: &mut App, id: &str, done: bool, folder: &str) -> Changed {
    let held = app
        .settings
        .home_todos
        .iter()
        .find(|todo| todo.id == id && is_for(todo, folder));
    let Some(was) = held.map(|todo| todo.done) else {
        let none = "No such to-do. Read them with todos_list.";
        return (Err(none.into()), Task::none());
    };
    let mut saved = Task::none();
    if was != done {
        let next = todos::toggled(&app.settings.home_todos, id);
        saved = super::notebook::commit(app, next);
    }
    (Ok(todos_json(app, folder)), saved)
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
