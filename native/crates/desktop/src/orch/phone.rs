//! What a paired phone reads of the Orchestrator and may ask of it, in the same names and states as the window.

use super::words::{self, NAME_SHOWN};
use dawsha_orchestrator::{questions, Run, RunState, Task, TaskState};
use serde_json::{json, Value};

/// The most runs a phone is sent, newest first.
pub const MOST_RUNS: usize = 10;

/// What a phone draws of one run, in the window's names and states.
pub fn row(run: &Run) -> Value {
    let (done, all) = run.progress();
    let question = run.asks_person().filter(|_| run.is_open()).map(|question| {
        json!({
            "id": question.id,
            "text": question.text,
            "options": question.options,
            // A yes to this one is given on the PC only.
            "pc": questions::grants(question),
        })
    });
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
            .map(|(at, task)| task_row(run, at, task))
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

fn task_row(run: &Run, at: usize, task: &Task) -> Value {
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
