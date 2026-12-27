//! The window's side of `dawsha-factory`. Who calls is proven by the pane's secret and the project is the one its
//! folder belongs to. Nothing here starts a run, agrees to a plan or changes one.

use super::orch_inbox::{added_project, gather, keep};
use super::{notebook_links, session_tools::answer, App, Msg};
use crate::inbox_items::{cut, Source, DETAIL_MAX, TITLE_MAX};
use crate::inbox_store::{Added, PROJECT_MAX, SESSION_MAX};
use crate::mcp_attach;
use crate::pane::Kind;
use dawsha_cli::factory_mcp::TOOLS;
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use dawsha_orchestrator::rules::key;
use dawsha_orchestrator::Run;
use iced::Task;
use serde_json::{json, Value};
use std::sync::mpsc::Sender;

const OFF: &str = "Inbox and runs are off for this project. The person can turn them on under MCP.";
const TOOL_OFF: &str = "This tool is off. The person can turn it on under MCP in Dawsha.";
const HOW: &str = "Use the tools of the dawsha-factory MCP server.";
const OF_A_RUN: &str = "A session of a run does not have these tools.";
const NO_PROJECT: &str = "No project by that name can be read from here.";
/// The most runs, tasks, findings and questions one reply holds.
const LISTED: usize = 40;

/// The arguments a new pane in `cwd` gets for the server. `extra` is what it is already started with: a session of a
/// run carries the Orchestrator's own server and gets none.
pub(super) fn launch_args(app: &App, kind: Kind, cwd: &str, extra: &[String]) -> Vec<String> {
    let access = &app.settings.factory_tools;
    let of_a_run = extra.iter().any(|arg| mcp_attach::is_of_a_run(arg));
    let project = added_project(&app.settings.project_folders(), cwd);
    let on = project.is_some_and(|project| access.is_on(&project));
    match &app.session_tools.entries {
        Some(entries) if on && access.any_tool() && !of_a_run => {
            mcp_attach::factory_args(&entries.factory, kind)
        }
        _ => Vec::new(),
    }
}

struct Caller {
    session: SessionId,
    project: String,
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
    let projects = app.settings.project_folders();
    let project = notebook_links::pane_project(app, session)
        .and_then(|folder| added_project(&projects, &folder))
        .filter(|project| app.settings.factory_tools.is_on(project))
        .ok_or(OFF)?;
    match app.settings.factory_tools.tool(at) {
        true => Ok(Caller { session, project }),
        false => Err(TOOL_OFF.into()),
    }
}

/// Answers one `factory` request of an authenticated agent pane.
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
    let mut saved = Task::none();
    let result = caller(app, session, agent, tool).and_then(|caller| match tool {
        "inbox_list" => wanted(app, &caller, &input).map(|p| inbox_list(app, &p)),
        "runs_list" => wanted(app, &caller, &input).map(|p| runs_list(app, &p)),
        "run_status" => run_status(app, input["id"].as_str().unwrap_or_default()),
        "inbox_add" => add(app, &caller, &input["title"], &input["detail"], false).map(|task| {
            saved = task;
            json!({ "added": true })
        }),
        "run_draft" => add(app, &caller, &input["goal"], &input["goal"], true).map(|task| {
            saved = task;
            json!({ "drafted": true, "next": "The person decides whether to start it." })
        }),
        _ => Err(HOW.into()),
    });
    answer(app, reply, result);
    saved
}

/// The project asked about: the caller's own, or another by name where the person turned the tools on.
fn wanted(app: &App, caller: &Caller, input: &Value) -> Result<String, String> {
    let Some(name) = input["project"].as_str().filter(|name| !name.is_empty()) else {
        return Ok(caller.project.clone());
    };
    app.settings
        .project_folders()
        .into_iter()
        .find(|folder| {
            app.settings.factory_tools.is_on(folder)
                && crate::cli::project_name(app, folder).eq_ignore_ascii_case(name)
        })
        .ok_or_else(|| NO_PROJECT.into())
}

fn source_word(source: Source) -> &'static str {
    match source {
        Source::Broken => "broken",
        Source::Review => "review",
        Source::Story => "story",
        Source::Note => "note",
        Source::Agent => "agent",
    }
}

fn inbox_list(app: &App, project: &str) -> Value {
    // Someone who keeps agents off their notes keeps them off here too.
    let notes = app.settings.session_tools.note_tool(0);
    let items: Vec<Value> = gather(app)
        .into_iter()
        .filter(|item| key(&item.project) == key(project))
        .filter(|item| notes || item.source != Source::Note)
        .map(|item| {
            json!({
                "from": source_word(item.source),
                "title": item.title,
                "place": item.place,
                "when": item.when,
                "detail": item.detail,
            })
        })
        .collect();
    json!({ "project": crate::cli::project_name(app, project), "items": items })
}

fn short(text: &str) -> String {
    cut(text, TITLE_MAX, false)
}

fn word<T: serde::Serialize>(value: &T) -> Value {
    let value = serde_json::to_value(value).unwrap_or_default();
    match value.get("at") {
        Some(at) => at.clone(),
        None => value,
    }
}

fn run_row(run: &Run) -> Value {
    let (done, tasks) = run.progress();
    json!({
        "id": run.id,
        "goal": short(&run.goal),
        "state": word(&run.state),
        "done": done,
        "tasks": tasks,
        "asksThePerson": run.asks_person().is_some(),
    })
}

fn runs_list(app: &App, project: &str) -> Value {
    let runs: Vec<Value> = app
        .orchestrator
        .runs
        .iter()
        .rev()
        .filter(|run| key(&run.project) == key(project))
        .take(LISTED)
        .map(|run| run_row(run))
        .collect();
    json!({ "runs": runs })
}

fn run_status(app: &App, id: &str) -> Result<Value, String> {
    let run = app
        .orchestrator
        .run(id)
        .filter(|run| app.settings.factory_tools.is_on(&run.project))
        .ok_or("No such run. Read them with runs_list.")?;
    let tasks: Vec<Value> = run
        .tasks
        .iter()
        .take(LISTED)
        .map(|task| json!({ "title": short(&task.title), "state": word(&task.state) }))
        .collect();
    let findings: Vec<Value> = run
        .findings
        .iter()
        .take(LISTED)
        .map(|found| json!({ "title": short(&found.title), "state": word(&found.state) }))
        .collect();
    let questions: Vec<String> = run
        .questions
        .iter()
        .filter(|question| question.answer.is_none())
        .take(LISTED)
        .map(|question| short(&question.text))
        .collect();
    let mut row = run_row(run);
    row["tasks"] = tasks.into();
    row["findings"] = findings.into();
    row["openQuestions"] = questions.into();
    Ok(row)
}

/// Puts an item in the caller's own project, within what one session and one project may hold.
fn add(
    app: &mut App,
    caller: &Caller,
    title: &Value,
    detail: &Value,
    draft: bool,
) -> Result<Task<Msg>, String> {
    let title = title.as_str().and_then(|text| text.lines().next());
    let title = short(title.unwrap_or_default());
    if title.is_empty() {
        return Err("Give it a title.".into());
    }
    let by_session = app.inbox_held.by_session.get(&caller.session);
    if by_session.copied().unwrap_or(0) >= SESSION_MAX {
        return Err(format!(
            "This session has added {SESSION_MAX} items already."
        ));
    }
    let project = key(&caller.project);
    let held = app.inbox_held.added.iter();
    if held.filter(|a| key(&a.project) == project).count() >= PROJECT_MAX {
        return Err("This project's inbox is full. The person can remove items.".into());
    }
    let item = Added {
        id: dawsha_orchestrator::store::new_id(),
        project: caller.project.clone(),
        title,
        detail: cut(detail.as_str().unwrap_or_default(), DETAIL_MAX, true),
        draft,
        at: crate::services::now_millis(),
    };
    *app.inbox_held.by_session.entry(caller.session).or_insert(0) += 1;
    let next = app.inbox_held.added.iter().cloned().chain([item]).collect();
    Ok(keep(app, next))
}
