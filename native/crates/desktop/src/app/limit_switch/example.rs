//! Made-up states of the feature, for looking at its screens.

use super::{offer, Subject};
use crate::app::{App, Msg};
use crate::limit_switch::KNOWN;
use crate::orch::OrchUiMsg;
use dawsha_orchestrator::moves::{self, Moved};
use dawsha_orchestrator::{Agent, TaskState};
use iced::Task;
use std::sync::Arc;

fn agent(kind: &str, model: &str) -> Agent {
    Agent {
        kind: kind.to_owned(),
        model: Some(model.to_owned()),
    }
}

pub(super) fn show(app: &mut App, kind: &str) -> Task<Msg> {
    let shown = super::super::update(app, Msg::OrchUi(OrchUiMsg::Example("line".into())));
    app.limit_switch.offers.clear();
    app.limit_switch.dialog = kind == "order";
    let now = super::now_ms();
    let Some(run) = app.orch.example.first_mut() else {
        return shown;
    };
    let run = Arc::make_mut(run);
    let working = run
        .tasks
        .iter()
        .position(|t| t.state == TaskState::Working)
        .unwrap_or(0);
    let Some(task) = run.tasks.get(working).map(|t| t.id.clone()) else {
        return shown;
    };
    let luna = agent("codex", "gpt-luna");
    if kind == "ask" {
        let until = now + 19 * 60 * 60 * 1000;
        run.tasks[working].agent = luna.clone();
        run.tasks[working].state = TaskState::Limited { until: Some(until) };
        let body = format!(
            "{} is half done. Luna is back tomorrow at 09:00. Sonnet can go on from its notes.",
            run.tasks[working].title
        );
        let subject = Subject::Task(run.id.clone(), task);
        let asked = offer(subject, until, &luna, &KNOWN[1], body);
        app.limit_switch.offers.push(asked);
        return shown;
    }
    let files: Vec<String> = (1..=6).map(|n| format!("src/card/part{n}.ts")).collect();
    run.tasks[working].agent = agent("claude", "sonnet");
    let moved = Moved {
        task: task.clone(),
        from: luna,
        to: agent("claude", "sonnet"),
        from_name: "Luna".into(),
        to_name: "Sonnet".into(),
        at: now,
        until: now + 1,
        files: 6,
        full: false,
        handover: moves::handover(run, &task, "Luna", &files),
    };
    run.moves.push(moved);
    shown
}
