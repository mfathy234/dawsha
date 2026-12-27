//! `dawsha orch ...`: what the `dawsha-orchestrator` server asks for. The window decides who calls from the pane that
//! proved itself, never from the call: the Orchestrator's own session, or the session of one task of one run.

use super::actions::add_rule;
use super::change::{advance, change, now_ms, open_session, put, run_of, tell};
use super::{factory, finish, launch, weeding};
use crate::app::files::scm::baseline_key;
use crate::app::{App, Msg};
use dawsha_cli::orchestrator_mcp::{PLANNER_TOOLS, WORKER_TOOLS};
use dawsha_cli::{Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_orchestrator::factory::Role;
use dawsha_orchestrator::{
    flow, plan, questions, schedule, steps, AnsweredBy, Check, Run, RunState, TaskState,
};
use iced::Task;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// How long `ask` waits before it tells the worker to ask again; agents give a tool call 150 seconds.
const ASK_WAIT: Duration = Duration::from_secs(110);
pub(super) const WRONG: &str = "Invalid tool arguments.";

/// A worker's `ask` that has no answer yet.
pub(super) struct PendingAsk {
    pub run: String,
    pub task: String,
    pub question: String,
    pub deadline: Instant,
    pub reply: Sender<Reply>,
}

#[derive(Debug, Clone)]
pub(super) struct Caller {
    pub run: String,
    /// None for the Orchestrator's own session.
    pub task: Option<String>,
}

/// Why a task's session may not use a tool that is another kind of session's; None when it may.
fn not_its_own(app: &App, caller: &Caller, tool: &str) -> Option<&'static str> {
    let run = app.orchestrator.run(&caller.run)?;
    let role = run.task(caller.task.as_deref()?)?.role;
    if steps::tools_of(role).contains(&tool) {
        return None;
    }
    Some(match tool {
        "tried" => "Only a session that builds or fixes a task shows what it tried.",
        "found" => "Only a session that tries to break the finished work reports findings.",
        "weed" => "Only the night's clean-up session hands in clean-ups.",
        _ => "This session works alone and cannot ask. Take the careful way, and say what you chose in `report`.",
    })
}

pub(super) fn send(app: &App, reply: &Sender<Reply>, result: Result<Value, String>) {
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

/// The run and role of the pane that calls, when it is one of a run.
fn caller(app: &App, request: &Request) -> Option<Caller> {
    let pane = request.pane.as_ref()?;
    let session: SessionId = {
        let host = app.agents.host.lock();
        host.panes
            .authenticate(&pane.id, &pane.token)
            .filter(|identity| identity.agent != "shell")?
            .session
    };
    let place = app.orchestrator.run_of(session)?;
    let saved = match place.task {
        Some(task) => task.session.as_ref(),
        None => place.run.session.as_ref(),
    };
    let key = app
        .panes
        .iter()
        .find(|p| p.snapshot.session == session)
        .and_then(|p| p.launch.as_ref())
        .map(|l| baseline_key(session, l.started_at));
    // A pane that reuses the number of an earlier session is not that session.
    if saved.is_some() && key.is_some() && saved != key.as_ref() {
        return None;
    }
    Some(Caller {
        run: place.run.id.clone(),
        task: place.task.map(|task| task.id.clone()),
    })
}

pub(crate) fn request(app: &mut App, request: Request, reply: Sender<Reply>) -> Task<Msg> {
    let Some(caller) = caller(app, &request) else {
        send(
            app,
            &reply,
            Err("Only the sessions the Orchestrator started can use these tools.".into()),
        );
        return Task::none();
    };
    let words: Vec<&str> = request.args.iter().map(String::as_str).collect();
    let ["orch", tool, arguments] = words.as_slice() else {
        send(app, &reply, Err(WRONG.into()));
        return Task::none();
    };
    let tools: &[&str] = if caller.task.is_some() {
        &WORKER_TOOLS
    } else {
        &PLANNER_TOOLS
    };
    let refused = if !app.settings.orchestrator.enabled {
        Some("The Orchestrator is off.")
    } else if !tools.contains(tool) {
        Some("This session cannot use that tool.")
    } else if let Some(why) = not_its_own(app, &caller, tool) {
        Some(why)
    } else if !app.settings.orchestrator.tool_on(tool) {
        Some("The person turned this tool off.")
    } else if app
        .orchestrator
        .run(&caller.run)
        .is_none_or(|run| !run.is_open())
        && !matches!(*tool, "work_get" | "rules_get")
    {
        Some("This work has ended.")
    } else {
        None
    };
    if let Some(why) = refused {
        send(app, &reply, Err(why.into()));
        return Task::none();
    }
    match *tool {
        "ask" => return ask(app, &caller, arguments, reply),
        "tried" => return factory::tried(app, &caller, arguments, reply),
        "found" => return factory::found(app, &caller, arguments, reply),
        "weed" => return weeding::begin(app, &caller, arguments, reply),
        _ => {}
    }
    let (result, task) = match carry_out(app, &caller, tool, arguments) {
        Ok((value, task)) => (Ok(value), task),
        Err(error) => (Err(error), Task::none()),
    };
    send(app, &reply, result);
    task
}

pub(super) fn read<'a, T: Deserialize<'a>>(arguments: &'a str) -> Result<T, String> {
    serde_json::from_str(arguments).map_err(|_| WRONG.to_string())
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Question {
    question_id: Option<String>,
    question: Option<String>,
    why: String,
    options: Vec<String>,
    answer: Option<String>,
    allowed: Option<bool>,
    no_rule: bool,
    to_person: bool,
    task: Option<String>,
    files: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportedStep {
    text: String,
    #[serde(default)]
    done: bool,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Said {
    steps: Vec<ReportedStep>,
    summary: Option<String>,
    finished: bool,
    check: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Planned {
    tasks: Vec<plan::Draft>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    task: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Verdict {
    task: String,
    accept: bool,
    #[serde(default)]
    feedback: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    text: String,
}

/// Only Dawsha asks the question about rewritten checks, so an agent cannot get a yes under its name.
fn own_words(said: &Question) -> Result<(), String> {
    let taken = [&said.question, &said.answer]
        .into_iter()
        .flatten()
        .any(|text| text.trim_start().starts_with(questions::REWRITTEN));
    if taken {
        return Err("Ask that in other words.".into());
    }
    Ok(())
}

fn answered(run: &Run, question: &str) -> Option<Value> {
    let held = run.questions.iter().find(|q| q.id == question)?;
    let answer = held.answer.as_ref()?;
    Some(json!({ "answer": answer, "allowed": held.allowed }))
}

fn ask(app: &mut App, caller: &Caller, arguments: &str, reply: Sender<Reply>) -> Task<Msg> {
    let task = caller.task.clone().unwrap_or_default();
    let asked = read::<Question>(arguments).and_then(|asked| {
        own_words(&asked)?;
        let run = run_of(app, &caller.run).ok_or("This work has ended.")?;
        let fixes = run.task(&task).is_some_and(|t| t.role == Role::Fix);
        if fixes && !asked.files.is_empty() {
            return Err("A fix stays inside the files of the agreed plan. If it cannot be fixed there, say so in `report`.".into());
        }
        match asked.question_id {
            Some(id) => run
                .questions
                .iter()
                .any(|q| q.id == id && q.task.as_deref() == Some(&task))
                .then_some(id)
                .ok_or_else(|| "You asked no question with that id.".to_string()),
            None => {
                // With no Orchestrator to answer, the question goes to the person.
                let starting = app
                    .orchestrator
                    .engine
                    .launches
                    .iter()
                    .any(|l| l.of(&caller.run, None));
                let alone = (!starting && open_session(app, &caller.run, None).is_none())
                    || !app.settings.orchestrator.tool_on("answer");
                let more = !asked.files.is_empty();
                let yes_no = ["Yes".to_string(), "No".to_string()];
                let new = questions::Asked {
                    task: Some(&task),
                    text: asked.question.as_deref().unwrap_or_default(),
                    why: &asked.why,
                    options: if more { &yes_no } else { &asked.options },
                    for_person: alone,
                    files: &asked.files,
                };
                let (next, id) = questions::ask(&run, &new, now_ms())?;
                let fresh = next.questions.len() != run.questions.len();
                put(app, next);
                if fresh && more {
                    app.status = "A task asks to change more files.".into();
                }
                if fresh && !alone && !more {
                    let words = format!(
                        "The task {task} asks ({id}): {} Why: {} Answer it with `answer`.",
                        new.text, new.why
                    );
                    tell(app, &caller.run, None, &words);
                }
                Ok(id)
            }
        }
    });
    let question = match asked {
        Ok(question) => question,
        Err(error) => {
            send(app, &reply, Err(error));
            return Task::none();
        }
    };
    if let Some(value) = run_of(app, &caller.run).and_then(|run| answered(&run, &question)) {
        send(app, &reply, Ok(value));
        return Task::none();
    }
    app.orchestrator.engine.asks.push(PendingAsk {
        run: caller.run.clone(),
        task,
        question,
        deadline: Instant::now() + ASK_WAIT,
        reply,
    });
    Task::none()
}

/// Gives an answer to whoever waits for it; a worker that stopped waiting gets it as a prompt.
pub(super) fn deliver(app: &mut App, id: &str, question: &str) {
    let Some(run) = run_of(app, id) else {
        return;
    };
    let Some(value) = answered(&run, question) else {
        return;
    };
    let (waiting, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut app.orchestrator.engine.asks)
        .into_iter()
        .partition(|ask| ask.run == id && ask.question == question);
    app.orchestrator.engine.asks = rest;
    for ask in &waiting {
        send(app, &ask.reply, Ok(value.clone()));
    }
    let held = run.questions.iter().find(|q| q.id == question);
    let Some(held) = held.filter(|q| !q.text.starts_with(questions::REWRITTEN)) else {
        return;
    };
    let answer = held.answer.as_deref().unwrap_or_default();
    let words = format!("Answer to the question \"{}\": {answer}", held.text);
    if waiting.is_empty() {
        if let Some(task) = &held.task {
            tell(app, id, Some(task), &words);
        }
    }
    if held.answered_by == Some(AnsweredBy::Person) {
        tell(app, id, None, &words);
    }
}

/// Lets go of the waiting asks of a task, or of a whole run.
pub(super) fn release(app: &mut App, id: &str, task: Option<&str>) {
    let (gone, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut app.orchestrator.engine.asks)
        .into_iter()
        .partition(|ask| ask.run == id && task.is_none_or(|task| ask.task == task));
    app.orchestrator.engine.asks = rest;
    for ask in gone {
        send(app, &ask.reply, Err("This work was stopped.".into()));
    }
}

/// Tells the workers whose wait is over to ask again.
pub(super) fn expire(app: &mut App, now: Instant) {
    let (late, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut app.orchestrator.engine.asks)
        .into_iter()
        .partition(|ask| now >= ask.deadline);
    app.orchestrator.engine.asks = rest;
    for ask in late {
        let value = json!({
            "pending": true,
            "question_id": ask.question,
            "next": "No answer yet. Call ask again with only this question_id to keep waiting.",
        });
        send(app, &ask.reply, Ok(value));
    }
}

fn state_word(state: &TaskState) -> &'static str {
    match state {
        TaskState::Waiting => "waiting",
        TaskState::NeedsAnswer { .. } => "waits for an answer",
        TaskState::Working => "working",
        TaskState::Checking => "being checked",
        TaskState::Limited { .. } => "waits for a usage limit",
        TaskState::Failed => "failed",
        TaskState::Stopped => "stopped",
        TaskState::Done => "done",
    }
}

fn role_word(role: Role) -> &'static str {
    match role {
        Role::Build => "builds",
        Role::Fix => "fixes a finding",
        Role::Break => "tries to break the work",
        Role::Weed => "cleans up",
    }
}

fn work(run: &Run, caller: &Caller) -> Value {
    let tasks: Vec<Value> = run
        .tasks
        .iter()
        .map(|task| {
            let mut row = json!({
                "id": task.id, "title": task.title, "goal": task.goal, "state": state_word(&task.state),
                "does": role_word(task.role),
                "may_change": task.may_change, "needs": task.needs, "agent": task.agent.kind,
                "summary": task.summary,
            });
            if caller.task.is_none() {
                row["worktree"] = json!(task.worktree);
                row["changed"] = json!(task.changed);
                let tried: Vec<&str> = task.shots.iter().map(|shot| shot.title.as_str()).collect();
                row["tried"] = json!(tried);
            }
            row
        })
        .collect();
    let questions: Vec<Value> = run
        .questions
        .iter()
        .filter(|q| caller.task.is_none() || q.task == caller.task)
        .map(|q| {
            json!({ "id": q.id, "task": q.task, "question": q.text, "answer": q.answer, "for_person": q.for_person })
        })
        .collect();
    // Titles only: what another agent wrote is listed, never passed on as words to follow.
    let findings: Vec<Value> = run
        .findings
        .iter()
        .map(|f| json!({ "id": f.id, "title": f.title, "about": f.about, "fix": f.fix, "round": f.round }))
        .collect();
    json!({
        "goal": run.goal, "branch": run.branch, "your_task": caller.task,
        "tasks": tasks, "questions": questions, "findings": findings,
    })
}

fn carry_out(
    app: &mut App,
    caller: &Caller,
    tool: &str,
    arguments: &str,
) -> Result<(Value, Task<Msg>), String> {
    let id = caller.run.as_str();
    let run = run_of(app, id).ok_or("This work has ended.")?;
    let quiet = |value| Ok((value, Task::none()));
    match tool {
        "work_get" => quiet(work(&run, caller)),
        "rules_get" => quiet(json!({ "rules": app.orchestrator.rules(&run.project) })),
        "report" => {
            let said: Said = read(arguments)?;
            let task = caller.task.as_deref().ok_or(WRONG)?;
            let steps: Vec<(String, bool)> =
                said.steps.into_iter().map(|s| (s.text, s.done)).collect();
            let summary = said.summary.as_deref();
            put(
                app,
                flow::report(&run, task, &steps, summary, said.finished, now_ms())?,
            );
            factory::note_check(app, id, task, said.check.as_deref());
            if !said.finished {
                return quiet(json!({ "noted": true }));
            }
            let added = run
                .task(task)
                .is_some_and(|t| matches!(t.role, Role::Break | Role::Weed));
            if added {
                let next = "Noted. You are done; this session ends now.";
                let ended = factory::ended(app, id, task, None);
                return Ok((json!({ "noted": true, "next": next }), ended));
            }
            let next = "Dawsha now checks your files and runs the checks. Stop here; you are told if something must change.";
            Ok((
                json!({ "noted": true, "next": next }),
                finish::inspect(app, id, task),
            ))
        }
        "plan_set" => {
            let planned: Planned = read(arguments)?;
            let next = plan::set(&run, &planned.tasks)?;
            let asks = next.state == RunState::NeedsApproval;
            let count = next.tasks.len();
            put(app, next);
            if asks {
                app.status = super::PLAN_READY.into();
            }
            let next = if asks {
                "Wait. Nothing starts until the person agrees."
            } else {
                "The plan is updated."
            };
            Ok((json!({ "tasks": count, "next": next }), advance(app, id)))
        }
        "task_start" => {
            let named: Named = read(arguments)?;
            if run.state != RunState::Working {
                return Err("Nothing can start now: the person has not agreed, paused, or it is not night yet.".into());
            }
            let task = run.task(&named.task).ok_or("There is no such task.")?;
            if task.state == TaskState::Working {
                return quiet(json!({ "state": "working" }));
            }
            if let Some(why) = schedule::blocker(&run, task, &[], now_ms()) {
                return Err(why);
            }
            if !app.orchestrator.engine.recovered {
                return Err("Dawsha is still starting. Try again in a moment.".into());
            }
            Ok((
                json!({ "state": "starting" }),
                launch::start_task(app, id, &named.task, None),
            ))
        }
        "task_accept" => {
            let verdict: Verdict = read(arguments)?;
            let key = (id.to_string(), verdict.task.clone());
            if !app.orchestrator.engine.reviews.contains_key(&key) {
                return Err("That task does not wait for your word.".into());
            }
            if verdict.accept {
                return Ok((
                    json!({ "accepted": true }),
                    finish::integrate(app, id, &verdict.task),
                ));
            }
            let feedback = verdict.feedback.trim();
            if feedback.is_empty() {
                return Err("Say what is missing in feedback.".into());
            }
            change(app, id, |run| {
                let check = Check {
                    name: "Review".into(),
                    passed: false,
                    output: feedback.to_string(),
                };
                let changed = run
                    .task(&verdict.task)
                    .map(|t| t.changed.clone())
                    .unwrap_or_default();
                flow::checked(run, &verdict.task, &[check], &changed)
            });
            Ok((
                json!({ "sent_back": true }),
                finish::fail_round(app, id, &verdict.task, feedback),
            ))
        }
        "rule_add" => {
            let rule: Text = read(arguments)?;
            add_rule(app, &run.project, &rule.text)?;
            quiet(json!({ "rules": app.orchestrator.rules(&run.project) }))
        }
        "answer" => {
            let said: Question = read(arguments)?;
            own_words(&said)?;
            if !said.files.is_empty() {
                return Err("Only a task asks for more files.".into());
            }
            answer(app, &run, said)
        }
        _ => Err("Unknown tool.".into()),
    }
}

/// The Orchestrator answers a worker, leaves a question to the person, or asks them one of its own.
fn answer(app: &mut App, run: &Run, said: Question) -> Result<(Value, Task<Msg>), String> {
    const ALONE: &str = "The person asked you to decide alone. Decide, and answer with no_rule.";
    let id = run.id.as_str();
    let now = now_ms();
    let Some(question) = said.question_id else {
        if !run.ask {
            return Err(ALONE.into());
        }
        let new = questions::Asked {
            task: said.task.as_deref(),
            text: said.question.as_deref().unwrap_or_default(),
            why: &said.why,
            options: &said.options,
            for_person: true,
            files: &[],
        };
        let (next, asked) = questions::ask(run, &new, now)?;
        super::notice_question(app, id);
        put(app, next);
        return Ok((json!({ "question_id": asked }), advance(app, id)));
    };
    if said.to_person {
        if !run.ask {
            return Err(ALONE.into());
        }
        put(app, questions::to_person(run, &question)?);
        super::notice_question(app, id);
        return Ok((json!({ "waits_for": "the person" }), advance(app, id)));
    }
    let text = said.answer.unwrap_or_default();
    let next = questions::answer(
        run,
        &question,
        &text,
        said.allowed,
        AnsweredBy::Orchestrator,
        now,
    )?;
    let next = match next.questions.iter().find(|q| q.id == question) {
        Some(held) if said.no_rule || !run.ask => {
            let line = format!("{} {text}", held.text);
            let task = held.task.clone();
            questions::decided(&next, task.as_deref(), &line, now)
        }
        _ => next,
    };
    put(app, next);
    deliver(app, id, &question);
    Ok((json!({ "answered": true }), advance(app, id)))
}
