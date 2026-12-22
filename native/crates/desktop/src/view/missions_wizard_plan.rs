//! The New mission page's last four steps: Analysis, Milestones, Workers and Review.

use super::missions_wizard::repository_label;
use crate::app::{App, Msg, WizardMsg};
use crate::missions_ui::steps;
use crate::missions_ui::wizard::{first_line, WizardState};
use crate::ui::{self, wizard as page, Look};
use dawsha_missions::workers::{worker_preset, Role as Job, MISSION_WORKERS};
use dawsha_missions::{Autonomy, MissionTask};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

/// The tallest the list of tasks gets before it scrolls.
const TASKS: f32 = 420.0;
/// The width of the list of tasks beside the task's fields.
const TASK_LIST: f32 = 260.0;
/// The most planning questions shown.
const QUESTIONS: usize = 30;

fn send(message: WizardMsg) -> Msg {
    Msg::Wizard(message)
}

fn number(value: i64) -> String {
    if value < 0 {
        String::new()
    } else {
        value.to_string()
    }
}

fn input<'a>(
    look: &Look,
    name: &'static str,
    value: &str,
    message: fn(String) -> WizardMsg,
) -> Element<'a, Msg> {
    page::labelled(
        look,
        name,
        ui::field(look, "", value).on_input(move |v| send(message(v))),
    )
}

pub(super) fn analysis<'a>(
    app: &'a App,
    state: &'a WizardState,
    look: &Look,
) -> Vec<Element<'a, Msg>> {
    let mut body = vec![input(
        look,
        "Mission name",
        &state.plan.title,
        WizardMsg::Name,
    )];
    for repo in &state.repos {
        let head: String = repo.head.chars().take(9).collect();
        body.push(page::hint(
            look,
            format!(
                "{} · {} tracked files · {head}",
                repository_label(state, &repo.root),
                repo.files.len()
            ),
        ));
    }
    let matched = state
        .plan
        .tasks
        .iter()
        .filter(|t| !t.paths.is_empty() && !t.repo.is_empty())
        .count();
    body.push(page::heading(
        look,
        format!(
            "{matched} of {} tasks matched files",
            state.plan.tasks.len()
        ),
    ));
    body.push(page::hint(look, "File suggestions use paths and names. Verify ownership, dependencies and estimates in the next step."));
    if !state.questions.is_empty() {
        body.push(page::heading(look, "Questions to resolve"));
        for question in state.questions.iter().take(QUESTIONS) {
            body.push(page::hint(look, question.clone()));
        }
        if state.questions.len() > QUESTIONS {
            body.push(page::hint(
                look,
                format!(
                    "Plus {} more. Review the source before proceeding.",
                    state.questions.len() - QUESTIONS
                ),
            ));
        }
    }
    body.push(page::labelled(
        look,
        "Constraints and answers",
        page::area(
            look,
            &app.missions.editors.constraints,
            |a| send(WizardMsg::Constraints(a)),
            5,
        ),
    ));
    body
}

pub(super) fn milestones<'a>(
    app: &'a App,
    state: &'a WizardState,
    look: &Look,
) -> Vec<Element<'a, Msg>> {
    let mut list = column![].spacing(2);
    for (i, task) in state.plan.tasks.iter().enumerate() {
        let name = first_line(&task.title);
        let detail = if steps::complete(state, task) {
            task.milestone.clone()
        } else {
            "Needs details".into()
        };
        list = list.push(page::task_item(
            look,
            task.id.clone(),
            if name.is_empty() {
                "Untitled task".into()
            } else {
                name.to_string()
            },
            detail,
            i == state.task,
            send(WizardMsg::Task(i)),
        ));
    }
    let actions = row![
        ui::btn(look, ui::Kind::Default, "Add task").on_press(send(WizardMsg::AddTask)),
        ui::btn(look, ui::Kind::Ghost, "Remove task")
            .on_press_maybe((state.plan.tasks.len() > 1).then_some(send(WizardMsg::RemoveTask))),
    ]
    .spacing(10);
    let side = column![page::capped(look, list, TASKS), actions]
        .spacing(ui::tokens::SP3)
        .width(Length::Fixed(TASK_LIST));
    let editor = match state.current_task() {
        Some(task) => editor(app, state, task, look),
        None => Space::new().into(),
    };
    vec![row![side, editor].spacing(ui::tokens::SP4).into()]
}

fn editor<'a>(
    app: &'a App,
    state: &'a WizardState,
    task: &'a MissionTask,
    look: &Look,
) -> Element<'a, Msg> {
    let editors = &app.missions.editors;
    let mut repos = vec![ui::Choice::new("", "Choose a repository")];
    repos.extend(
        state
            .repos
            .iter()
            .map(|r| ui::Choice::new(r.root.clone(), repository_label(state, &r.root))),
    );
    column![
        page::labelled(
            look,
            "Task description",
            page::area(look, &editors.title, |a| send(WizardMsg::Title(a)), 5)
        ),
        row![
            input(look, "Milestone", &task.milestone, WizardMsg::Milestone),
            page::labelled(
                look,
                "Repository",
                page::dropdown(look, repos, &task.repo, |v| send(WizardMsg::TaskRepo(v)))
            ),
        ]
        .spacing(10),
        page::labelled(
            look,
            "Owned files",
            page::area(look, &editors.paths, |a| send(WizardMsg::Paths(a)), 3)
        ),
        page::hint(
            look,
            "List exact paths relative to the repository, one per line. Include any new files."
        ),
        page::labelled(
            look,
            "Acceptance tests",
            page::area(look, &editors.tests, |a| send(WizardMsg::Tests(a)), 4)
        ),
        page::hint(
            look,
            "Give the reviewer a check per line. These are criteria, not shell commands."
        ),
        input(
            look,
            "Verification command (optional)",
            task.verify_command.as_deref().unwrap_or_default(),
            WizardMsg::Verify
        ),
        page::hint(look, "Runs on this computer after the worker saves its result, in a clean checkout of that result without installed dependencies. If it fails, the worker sees the output and tries again. 60 second limit."),
        input(
            look,
            "Depends on task IDs",
            &state.needs_text,
            WizardMsg::Needs
        ),
        row![
            input(
                look,
                "Estimated minutes",
                &number(task.minutes),
                WizardMsg::Minutes
            ),
            input(
                look,
                "Estimated quota (%)",
                &number(task.quota),
                WizardMsg::Quota
            ),
        ]
        .spacing(10),
    ]
    .spacing(ui::tokens::SP3)
    .width(Length::Fill)
    .into()
}

pub(super) fn workers<'a>(state: &'a WizardState, look: &Look) -> Vec<Element<'a, Msg>> {
    let plan = &state.plan;
    let mut body = vec![
        page::heading(look, "Who works on this mission"),
        page::hint(look, "Pick at least two: one to do the work and a different one to review it. Each worker is a Claude, Codex or Antigravity session with a fixed job."),
    ];
    for (title, role) in [
        ("Does the work", Job::Implement),
        ("Reviews it", Job::Review),
    ] {
        body.push(page::heading(look, title));
        for preset in MISSION_WORKERS.iter().filter(|p| p.role == role) {
            let name = [preset.name, preset.model]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            body.push(page::choice_row(
                look,
                name,
                None,
                plan.workers.iter().any(|w| w.id == preset.id),
                send(WizardMsg::Worker(preset.id.into())),
                false,
            ));
        }
    }
    if let Some(primary) = plan
        .workers
        .first()
        .and_then(|w| worker_preset(&w.id, None))
    {
        body.push(page::hint(
            look,
            format!("Primary worker · {}", primary.name),
        ));
    }
    body.push(
        row![
            input(
                look,
                "Concurrent jobs",
                &number(plan.parallel),
                WizardMsg::Parallel
            ),
            input(
                look,
                "Quota reserve (%)",
                &number(plan.reserve),
                WizardMsg::Reserve
            ),
            input(look, "Retries", &number(plan.retries), WizardMsg::Retries),
        ]
        .spacing(10)
        .into(),
    );
    let modes = vec![
        ui::Choice::new("step", "Pause after each assignment"),
        ui::Choice::new("continuous", "Continue while ready"),
    ];
    let mode = match plan.autonomy {
        Autonomy::Step => "step",
        Autonomy::Continuous => "continuous",
    };
    body.push(page::labelled(
        look,
        "Execution",
        page::dropdown(look, modes, mode, |v| send(WizardMsg::Autonomy(v))),
    ));
    let switching = plan.allow_switch == Some(true);
    body.push(page::choice_row(
        look,
        "Allow automatic switching between selected providers",
        None,
        switching,
        send(WizardMsg::Switching(!switching)),
        false,
    ));
    body.push(page::hint(
        look,
        "Quota is an estimate. Stale readings prevent assignment. No paid API fallback.",
    ));
    body
}
