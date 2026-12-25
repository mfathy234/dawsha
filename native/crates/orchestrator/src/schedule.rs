//! Which tasks may start now.

use crate::model::{Run, RunState, Task, TaskState, MAX_AT_ONCE};
use crate::paths;

/// Whether a task occupies one of the places.
pub fn busy(task: &Task) -> bool {
    matches!(task.state, TaskState::Working | TaskState::Checking)
}

/// Whether a task's files are taken: it has begun and its work is not in yet.
pub fn holds(task: &Task) -> bool {
    match task.state {
        TaskState::Working | TaskState::Checking | TaskState::Limited { .. } => true,
        TaskState::NeedsAnswer { .. } => task.branch.is_some(),
        _ => false,
    }
}

fn needs_done(run: &Run, task: &Task) -> bool {
    task.needs
        .iter()
        .all(|id| run.task(id).is_some_and(|t| t.state == TaskState::Done))
}

/// An agent at its usage limit gets no new task.
fn limited(run: &Run, kind: &str, now: i64) -> bool {
    run.tasks.iter().any(|task| {
        task.agent.kind == kind
            && matches!(task.state, TaskState::Limited { until } if until.is_none_or(|at| at > now))
    })
}

/// Why this task cannot start now; None when it can.
pub fn blocker(run: &Run, task: &Task, taken: &[&Task], now: i64) -> Option<String> {
    if task.state != TaskState::Waiting {
        return Some("It is not waiting to start.".into());
    }
    if !needs_done(run, task) {
        return Some(format!("It waits for {}.", task.needs.join(", ")));
    }
    let working =
        run.tasks.iter().filter(|t| busy(t)).count() + taken.iter().filter(|t| !busy(t)).count();
    if working >= MAX_AT_ONCE {
        return Some(format!("{MAX_AT_ONCE} tasks are already working."));
    }
    if limited(run, &task.agent.kind, now) {
        return Some("Its agent waits for a usage limit.".into());
    }
    run.tasks
        .iter()
        .filter(|t| holds(t))
        .chain(taken.iter().copied())
        .find(|other| other.id != task.id && paths::overlap(&other.may_change, &task.may_change))
        .map(|other| format!("It changes the same files as {}.", other.id))
}

/// The tasks to start now, in the plan's order. Only an approved, working run starts anything.
pub fn startable(run: &Run, now: i64) -> Vec<String> {
    if run.state != RunState::Working {
        return Vec::new();
    }
    let mut taken: Vec<&Task> = Vec::new();
    for task in &run.tasks {
        if blocker(run, task, &taken, now).is_none() {
            taken.push(task);
        }
    }
    taken.iter().map(|task| task.id.clone()).collect()
}
