//! What a paired phone reads of the Orchestrator and may ask of it, in the same names and states as the window.

use super::words::{self, NAME_SHOWN};
use dawsha_orchestrator::{Action, Run, RunState, Task, TaskState};
use serde_json::{json, Value};

/// The most runs a phone is sent.
const MAX_RUNS: usize = 8;
/// The longest answer a phone may send.
const MAX_ANSWER: usize = 2000;

/// The newest runs first.
pub fn list<'a>(runs: impl DoubleEndedIterator<Item = &'a Run>) -> Value {
    let runs: Vec<Value> = runs.rev().take(MAX_RUNS).map(one).collect();
    json!({ "runs": runs })
}

fn one(run: &Run) -> Value {
    let (done, all) = run.progress();
    let question = run.asks_person().filter(|_| run.is_open()).map(
        |question| json!({ "id": question.id, "text": question.text, "options": question.options }),
    );
    let can = match run.state {
        RunState::Working => Some("pause"),
        RunState::Paused => Some("resume"),
        _ => None,
    };
    let running = |task: &Task| {
        matches!(
            task.state,
            TaskState::Working | TaskState::Checking | TaskState::Limited { .. }
        )
    };
    let listed = |now: bool| -> Vec<Value> {
        run.tasks
            .iter()
            .enumerate()
            .filter(|(_, task)| task.state != TaskState::Done && running(task) == now)
            .take(words::MAX_LISTED)
            .map(|(at, task)| row(run, at, task))
            .collect()
    };
    json!({
        "id": run.id,
        "project": words::leaf(&run.project),
        "badge": badge(&words::run_badge(run)),
        "done": done,
        "all": all,
        "question": question,
        "can": can,
        "now": listed(true),
        "next": listed(false),
    })
}

fn badge(badge: &words::Badge) -> Value {
    let look = match badge.look {
        words::Look::Quiet => "quiet",
        words::Look::Working => "working",
        words::Look::Asks => "asks",
        words::Look::Done => "done",
        words::Look::Failed => "failed",
    };
    json!({ "word": badge.word, "look": look })
}

fn row(run: &Run, at: usize, task: &Task) -> Value {
    let (agent, letter) = match task.agent.kind.as_str() {
        "codex" => ("codex", "X"),
        "agy" => ("agy", "A"),
        "local" => ("local", "L"),
        _ => ("claude", "C"),
    };
    let done = task.steps.iter().filter(|step| step.done).count();
    let sub = if matches!(task.state, TaskState::Working | TaskState::Checking)
        && !task.steps.is_empty()
    {
        format!("{done} of {} steps", task.steps.len())
    } else {
        words::task_note(run, at, crate::services::now_millis())
    };
    json!({
        "title": words::cut(&task.title, NAME_SHOWN),
        "sub": sub,
        "agent": agent,
        "letter": letter,
        "badge": badge(&words::task_badge(run, task)),
    })
}

/// The action a phone's request stands for, refused when the run no longer allows it.
pub fn action(run: &Run, request: &Value) -> Result<Action, String> {
    const GONE: &str = "The Orchestrator has moved on. Look again.";
    let id = run.id.clone();
    match request["do"].as_str() {
        Some("pause") if run.state == RunState::Working => Ok(Action::Pause { run: id }),
        Some("resume") if run.state == RunState::Paused => Ok(Action::Resume { run: id }),
        Some("answer") => {
            let asked = run.asks_person().filter(|_| run.is_open()).ok_or(GONE)?;
            if request["question"].as_str() != Some(asked.id.as_str()) {
                return Err(GONE.to_owned());
            }
            let answer = request["answer"].as_str().unwrap_or_default().trim();
            if answer.is_empty() || answer.chars().count() > MAX_ANSWER {
                return Err("Write an answer of up to 2000 characters.".to_owned());
            }
            Ok(Action::Answer {
                run: id,
                question: asked.id.clone(),
                answer: answer.to_owned(),
                allowed: None,
                remember: false,
            })
        }
        _ => Err(GONE.to_owned()),
    }
}
