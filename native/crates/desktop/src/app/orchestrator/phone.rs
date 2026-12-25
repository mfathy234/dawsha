//! What a paired phone reads and asks of the Orchestrator. The server has checked the device's permission.

use super::actions::try_out;
use crate::app::App;
use dawsha_orchestrator::{Action, Run};
use serde_json::{json, Value};

/// A run as a phone shows it: no folders, no terminal text.
fn row(run: &Run) -> Value {
    let project = run
        .project
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or_default();
    let tasks: Vec<Value> = run
        .tasks
        .iter()
        .map(|task| json!({ "id": task.id, "title": task.title, "state": task.state, "summary": task.summary }))
        .collect();
    let questions: Vec<Value> = run
        .questions
        .iter()
        .filter(|q| q.for_person && q.answer.is_none())
        .map(|q| {
            json!({ "id": q.id, "task": q.task, "question": q.text, "why": q.why, "options": q.options })
        })
        .collect();
    json!({
        "id": run.id, "project": project, "goal": run.goal, "state": run.state,
        "tasks": tasks, "questions": questions,
    })
}

pub fn runs(app: &App) -> Value {
    let runs: Vec<Value> = app.orchestrator.runs.iter().map(|run| row(run)).collect();
    json!({ "runs": runs })
}

/// What an action starts is run on the Orchestrator's next tick.
fn act(app: &mut App, action: Action) -> Result<Value, String> {
    let task = try_out(app, action)?;
    app.orchestrator.engine.later.push(task);
    Ok(json!({ "ok": true }))
}

pub fn answer(app: &mut App, request: &Value) -> Result<Value, String> {
    let text = |name: &str| {
        request
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
    };
    let action = Action::Answer {
        run: text("run").into(),
        question: text("question").into(),
        answer: text("answer").into(),
        allowed: request.get("allowed").and_then(Value::as_bool),
        remember: false,
    };
    act(app, action)
}

pub fn pause(app: &mut App, id: &str, pause: bool) -> Result<Value, String> {
    let run = id.to_string();
    let action = if pause {
        Action::Pause { run }
    } else {
        Action::Resume { run }
    };
    if app.orchestrator.run(id).is_none() {
        return Err("That work is no longer on the list.".into());
    }
    act(app, action)
}
