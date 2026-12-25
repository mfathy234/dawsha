//! What a to-do step shows: it turns only while its session is at work, and stands half filled when it is not.

use crate::chat_log::PlanLine;
use crate::frame::model::State;
use dawsha_chat::todo::Progress;

/// The mark of one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Done,
    Turning,
    Paused,
    Open,
}

/// Whether a session in this state is working on its list; a closed session has no state.
pub fn turns(state: Option<State>) -> bool {
    state == Some(State::Working)
}

pub fn mark(status: &str, state: Option<State>) -> Mark {
    match status {
        "completed" => Mark::Done,
        "in_progress" if turns(state) => Mark::Turning,
        "in_progress" => Mark::Paused,
        _ => Mark::Open,
    }
}

/// "1 in progress", or "1 paused" when nothing is at work on it.
pub fn active_words(active: usize, state: Option<State>) -> String {
    if turns(state) {
        format!("{active} in progress")
    } else {
        format!("{active} paused")
    }
}

pub fn active(plan: Option<&[PlanLine]>) -> usize {
    plan.map_or(0, |plan| {
        plan.iter()
            .filter(|step| step.status == "in_progress")
            .count()
    })
}

/// The short line of the sidebar and Home: the count, what is paused and the step.
pub fn line(progress: &Progress, plan: Option<&[PlanLine]>, state: Option<State>) -> String {
    let mut words = format!("To-dos {}/{}", progress.done, progress.total);
    let held = active(plan);
    if held > 0 && !turns(state) {
        words = format!("{words} · {}", active_words(held, state));
    }
    if !progress.current.is_empty() {
        words = format!("{words} · {}", progress.current);
    }
    words
}
