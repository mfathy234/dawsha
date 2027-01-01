//! What a paired phone reads and asks of the Orchestrator. The server has checked the device's permission.

use super::actions::try_out;
use crate::app::App;
use dawsha_orchestrator::{questions, Action};
use serde_json::{json, Value};

const ON_THE_PC: &str = crate::system_words::on(
    "Answer this one on your PC.",
    "Answer this one on your Mac.",
);

pub fn runs(app: &App) -> Value {
    let runs: Vec<Value> = app
        .orchestrator
        .runs
        .iter()
        .rev()
        .take(crate::orch::phone::MOST_RUNS)
        .map(|run| crate::orch::phone::row(run))
        .collect();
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
    let (run, question, answer) = (text("run"), text("question"), text("answer"));
    let allowed = request
        .get("allowed")
        .and_then(Value::as_bool)
        .or_else(|| questions::yes_no(answer));
    let grants = app
        .orchestrator
        .run(run)
        .and_then(|held| held.questions.iter().find(|q| q.id == question))
        .is_some_and(questions::grants);
    // A phone may refuse what widens a task or runs rewritten checks, never grant it.
    let no = allowed == Some(false) && questions::yes_no(answer) == Some(false);
    if grants && !no {
        return Err(ON_THE_PC.into());
    }
    let action = Action::Answer {
        run: run.into(),
        question: question.into(),
        answer: answer.into(),
        allowed,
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
