//! The queue's slots, order and how a running task is followed to its end.

use super::saved::{Task, TaskState};

/// Idle checks in a row, after the agent worked, that count as finished.
const SETTLED_IDLE_CHECKS: u8 = 2;

/// The queued tasks that may start now, so that no more than `limit` run.
pub fn available<'a>(tasks: &[&'a Task], limit: u32) -> Vec<&'a Task> {
    let running = tasks
        .iter()
        .filter(|t| t.state == TaskState::Running)
        .count();
    let slots = (limit as usize).saturating_sub(running);
    tasks
        .iter()
        .copied()
        .filter(|t| t.state == TaskState::Queued)
        .take(slots)
        .collect()
}

/// What the runner remembers about one running task between checks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tracker {
    pub saw_busy: bool,
    pub idle_checks: u8,
}

/// What a task's pane is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Busy,
    Idle,
    Exited(Option<i32>),
    Gone,
}

/// Where a running task stands after one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Running,
    Done,
    Failed,
}

/// Done after work then a settled idle, or on a clean exit; failed on an error exit or a closed pane.
pub fn next_state(tracker: Tracker, activity: Activity) -> (Tracker, Outcome) {
    match activity {
        Activity::Gone => (tracker, Outcome::Failed),
        Activity::Exited(code) if code.is_none_or(|c| c == 0) => (tracker, Outcome::Done),
        Activity::Exited(_) => (tracker, Outcome::Failed),
        Activity::Busy => (
            Tracker {
                saw_busy: true,
                idle_checks: 0,
            },
            Outcome::Running,
        ),
        Activity::Idle if !tracker.saw_busy => (tracker, Outcome::Running),
        Activity::Idle => {
            let idle_checks = tracker.idle_checks.saturating_add(1);
            let outcome = if idle_checks >= SETTLED_IDLE_CHECKS {
                Outcome::Done
            } else {
                Outcome::Running
            };
            (
                Tracker {
                    idle_checks,
                    ..tracker
                },
                outcome,
            )
        }
    }
}
