//! The form's last step: everything the draft will hold.

use crate::app::{App, Msg};
use crate::missions_ui::wizard::WizardState;
use crate::ui::{self, wizard as page, Ink, Look, Role};
use dawsha_missions::workers::worker_preset;
use dawsha_missions::{Autonomy, MissionTask};
use iced::alignment::Vertical;
use iced::widget::{column, container, row};
use iced::{Element, Length};

pub(super) fn review<'a>(
    app: &'a App,
    state: &'a WizardState,
    look: &Look,
) -> Vec<Element<'a, Msg>> {
    let plan = &state.plan;
    let minutes: i64 = plan.tasks.iter().map(|t| t.minutes).sum();
    let workers: Vec<&str> = plan
        .workers
        .iter()
        .map(|w| worker_preset(&w.id, None).map_or(w.id.as_str(), |p| p.name))
        .collect();
    let mode = match plan.autonomy {
        Autonomy::Step => "Pause after each assignment",
        Autonomy::Continuous => "Continue while ready",
    };
    let switching = if plan.allow_switch == Some(true) {
        "Automatic provider switching"
    } else {
        "Manual provider switching"
    };
    let mut body = vec![
        page::heading(look, plan.title.clone()),
        page::hint(look, plan.constraints.clone()),
        page::hint(
            look,
            format!(
                "{} · {minutes} estimated minutes · {}",
                counted(plan.tasks.len(), "task", "tasks"),
                counted(plan.parallel, "concurrent job", "concurrent jobs")
            ),
        ),
        page::hint(
            look,
            format!(
                "{} · {}% reserve · {}",
                workers.join(", "),
                plan.reserve,
                counted(plan.retries, "retry", "retries")
            ),
        ),
        page::hint(look, format!("{mode} · {switching}")),
    ];
    let existing = state
        .editing
        .as_ref()
        .and_then(|e| app.missions.missions.iter().find(|m| m.id == e.id));
    if let Some(mission) = existing {
        use dawsha_missions::planning::{plan_impact, scope_of};
        let changes = plan_impact(&scope_of(&mission.plan), &scope_of(plan));
        body.push(page::heading(look, "Changes to this mission"));
        body.push(page::hint(look, "Saving replaces this plan. Changed tasks and their dependents return to the queue. Unaffected checkpoints are retained. Approval is required again."));
        body.push(page::hint(
            look,
            if changes.is_empty() {
                "Task definitions are unchanged.".to_string()
            } else {
                format!("Changed tasks and dependents · {}", changes.join(", "))
            },
        ));
    }
    for task in &plan.tasks {
        body.push(card(task, look));
    }
    body.push(page::hint(
        look,
        "Saving a draft starts no workers. Approve separately after reviewing the plan.",
    ));
    body
}

fn card<'a>(task: &MissionTask, look: &Look) -> Element<'a, Msg> {
    let after = if task.needs.is_empty() {
        "Ready".to_string()
    } else {
        format!("After {}", task.needs.join(", "))
    };
    let mut lines = column![
        row![ui::t(
            look,
            Role::CardTitle,
            format!("{} · {}", task.id, task.milestone)
        )]
        .align_y(Vertical::Center),
        page::hint(look, task.title.clone()),
        page::hint(look, format!("{} · {}", task.repo, task.paths.join(", "))),
        page::hint(look, format!("Checks · {}", task.tests.join(" / "))),
    ]
    .spacing(ui::tokens::SP3);
    if let Some(command) = &task.verify_command {
        lines = lines.push(ui::tc(
            look,
            Role::Body,
            Ink::Text2,
            format!("Verification command · {command}"),
        ));
    }
    lines = lines.push(page::hint(
        look,
        format!(
            "{after} · {} min · {}% estimated quota",
            task.minutes, task.quota
        ),
    ));
    container(lines)
        .width(Length::Fill)
        .padding(iced::Padding {
            top: ui::tokens::SP2,
            ..iced::Padding::ZERO
        })
        .into()
}

fn counted<N: std::fmt::Display + PartialEq + From<u8>>(count: N, one: &str, many: &str) -> String {
    let word = if count == N::from(1) { one } else { many };
    format!("{count} {word}")
}
