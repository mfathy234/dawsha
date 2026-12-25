//! The second line of a Mini row: where the pull request stands, the to-do progress and the plan.

use crate::app::App;
use crate::frame::model::State;
use crate::mini::{Pill, Row};
use crate::todo_truth::Mark;

/// An idle session says where its pull request stands, above its plan.
pub(super) fn with_pull(
    app: &App,
    row: &Row,
    session_id: Option<u64>,
    details: Option<String>,
) -> Option<String> {
    let pull = session_id
        .filter(|_| row.pill == Pill::Idle)
        .and_then(|session| app.pr_watch.states.get(&session.to_string()))
        .map(dawsha_devops::watch_text::pr_line);
    let plan = details.filter(|_| !app.settings.mini_compact);
    match (pull, plan) {
        (Some(pull), Some(plan)) => Some(format!("{pull}\n{plan}")),
        (pull, plan) => pull.or(plan),
    }
}

pub(super) fn row_details(
    todo: Option<&dawsha_chat::todo::Progress>,
    plan: Option<&[crate::chat_log::PlanLine]>,
    state: Option<State>,
) -> Option<String> {
    let progress = todo.map(|todo| crate::todo_truth::line(todo, plan, state));
    let plan = plan
        .filter(|plan| !plan.is_empty())
        .map(|plan| plan_lines(plan, state));
    match (progress, plan) {
        (Some(progress), Some(plan)) => Some(format!("{progress}\n{plan}")),
        (Some(progress), None) => Some(progress),
        (None, Some(plan)) => Some(plan),
        (None, None) => None,
    }
}

fn plan_lines(plan: &[crate::chat_log::PlanLine], state: Option<State>) -> String {
    plan.iter()
        .map(|step| {
            let marker = match crate::todo_truth::mark(&step.status, state) {
                Mark::Done => "✓",
                Mark::Turning => "•",
                Mark::Paused => "◐",
                Mark::Open => "○",
            };
            let label = if step.status == "in_progress" {
                step.active.as_deref().unwrap_or(&step.label)
            } else {
                &step.label
            };
            format!("{marker} {label}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
