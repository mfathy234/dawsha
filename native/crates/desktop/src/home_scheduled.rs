//! The scheduled runs as Home shows them: which run next, and the prompt queue's one line. Pure.

use crate::automation::saved::{Automation, Schedule, TaskState};
use crate::automation::schedules::next_time;
use chrono::TimeZone;

/// The most runs the Scheduled card lists.
pub const CARD_SHOWN: usize = 4;

/// The enabled schedules with a run ahead of `now`, soonest first.
pub fn coming<'a, Z: TimeZone>(
    automation: &'a Automation,
    now: i64,
    zone: &Z,
) -> Vec<(i64, &'a Schedule)> {
    let mut runs: Vec<(i64, &Schedule)> = automation
        .schedules()
        .filter(|schedule| schedule.enabled)
        .filter_map(|schedule| next_time(schedule, now, zone).map(|at| (at, schedule)))
        .collect();
    runs.sort_by_key(|(at, _)| *at);
    runs
}

/// "Queue: 1 running · 2 waiting", or that the queue is empty.
pub fn queue_line(automation: &Automation) -> String {
    if automation.tasks().next().is_none() {
        return "The prompt queue is empty.".to_string();
    }
    let count = |state: TaskState| automation.tasks().filter(|t| t.state == state).count();
    format!(
        "Queue: {} running · {} waiting",
        count(TaskState::Running),
        count(TaskState::Queued)
    )
}
