//! The second line of a Mini row: where the pull request stands, the to-do progress and the plan.

use crate::app::App;
use crate::mini::{Pill, Row};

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
) -> Option<String> {
    let progress = todo.map(crate::app::todo_feed::progress_line);
    let plan = plan.filter(|plan| !plan.is_empty()).map(plan_lines);
    match (progress, plan) {
        (Some(progress), Some(plan)) => Some(format!("{progress}\n{plan}")),
        (Some(progress), None) => Some(progress),
        (None, Some(plan)) => Some(plan),
        (None, None) => None,
    }
}

fn plan_lines(plan: &[crate::chat_log::PlanLine]) -> String {
    plan.iter()
        .map(|step| {
            let marker = match step.status.as_str() {
                "completed" => "✓",
                "in_progress" => "•",
                _ => "○",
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
