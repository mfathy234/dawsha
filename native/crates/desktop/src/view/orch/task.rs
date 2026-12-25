//! One task: what it is for, who does it, what it may change, its steps, its checks and how to stop or retry it.

use super::{agent_name, chip, cut_text, mark, send};
use crate::app::{App, Msg};
use crate::orch::words::{self, GOAL_SHOWN, NAME_SHOWN};
use crate::orch::{Confirm, OrchUiMsg, Pick};
use crate::ui::tokens::{SP1, SP2, SP3};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Tone};
use dawsha_orchestrator::{Run, RunState, Task, TaskState};
use iced::widget::{column, container, row, Column, Row};
use iced::{Alignment, Element, Length};

const LABEL: f32 = 112.0;
/// Files and steps listed at most.
const LISTED: usize = 20;

pub(super) fn body<'a>(
    app: &'a App,
    look: &Look,
    run: &'a Run,
    task: &'a Task,
) -> Element<'a, Msg> {
    let back = ui::btn(look, Kind::Ghost, "All work")
        .size(ui::Size::Sm)
        .icon(icons::CHEVRON_LEFT)
        .on_press(send(OrchUiMsg::ShowTask(run.id.clone(), None)));
    let title = row![
        mark(app, look, &task.agent),
        container(cut_text(
            look,
            Role::CardTitle,
            Ink::Text,
            &task.title,
            NAME_SHOWN
        ))
        .width(Length::Fill),
        chip(look, &words::task_badge(run, task)),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let mut body = column![
        back,
        title,
        cut_text(
            look,
            Role::Secondary,
            Ink::Text2,
            &task.goal,
            GOAL_SHOWN * 2
        ),
        ui::seam(look),
        agent_row(app, look, run, task),
    ]
    .spacing(SP3);
    if app.orch.menu == Some(Pick::Task(run.id.clone(), task.id.clone())) {
        body = body.push(super::page::agent_choices(app, look, run, task));
    }
    body = body
        .push(ui::seam(look))
        .push(field(look, "May change", files(look, &task.may_change)));
    if !task.changed.is_empty() {
        body = body
            .push(ui::seam(look))
            .push(field(look, "Changed", files(look, &task.changed)));
    }
    if !task.reads.is_empty() {
        body = body
            .push(ui::seam(look))
            .push(field(look, "Only reads", files(look, &task.reads)));
    }
    if let Some(branch) = &task.branch {
        let place = row![
            ui::tc(look, Role::Secondary, Ink::Text, "Its own worktree,"),
            path_chip(look, branch)
        ]
        .spacing(SP1)
        .align_y(Alignment::Center)
        .wrap();
        body = body
            .push(ui::seam(look))
            .push(field(look, "Works in", place.into()));
    }
    if !task.steps.is_empty() {
        body = body.push(group(steps(look, task)));
    }
    body = body.push(group(checks(look, run, task)));
    let mut actions: Vec<Element<'a, Msg>> = Vec::new();
    if let Some(session) = task.session.as_ref().and_then(|s| s.parse::<u64>().ok()) {
        actions.push(
            ui::btn(look, Kind::Default, "Open the session")
                .on_press(send(OrchUiMsg::OpenSession(session)))
                .into(),
        );
    }
    match task.state {
        TaskState::Working
        | TaskState::Checking
        | TaskState::Limited { .. }
        | TaskState::NeedsAnswer { .. }
            if run.is_open() =>
        {
            let label = format!("Stop {}", ui::shorten(&task.title, 28));
            actions.push(
                ui::btn(look, Kind::DangerQuiet, label)
                    .on_press(send(OrchUiMsg::Ask(Confirm::StopTask {
                        run: run.id.clone(),
                        task: task.id.clone(),
                    })))
                    .into(),
            );
        }
        TaskState::Failed | TaskState::Stopped if run.is_open() => {
            actions.push(
                ui::btn(look, Kind::Primary, "Try again")
                    .on_press(send(OrchUiMsg::Retry {
                        run: run.id.clone(),
                        task: task.id.clone(),
                    }))
                    .into(),
            );
        }
        _ => {}
    }
    if !actions.is_empty() {
        body = body.push(group(Row::from_vec(actions).spacing(SP2).wrap()));
    }
    body.width(Length::Fill).into()
}

/// A part of the panel with a little more air above it than its rows have.
fn group<'a>(part: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(part)
        .padding(iced::Padding::ZERO.top(SP2))
        .width(Length::Fill)
        .into()
}

fn field<'a>(look: &Look, label: &'static str, value: Element<'a, Msg>) -> Element<'a, Msg> {
    row![
        container(ui::tc(look, Role::Secondary, Ink::Text3, label)).width(Length::Fixed(LABEL)),
        container(value).width(Length::Fill)
    ]
    .spacing(SP2)
    .align_y(Alignment::Center)
    .into()
}

fn agent_row<'a>(app: &App, look: &Look, run: &Run, task: &Task) -> Element<'a, Msg> {
    let name = row![
        mark(app, look, &task.agent),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text,
            agent_name(app, &task.agent)
        )
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let mut value = row![container(name).width(Length::Fill)].align_y(Alignment::Center);
    // A running or finished task keeps its agent.
    let free = run.is_open()
        && !matches!(
            task.state,
            TaskState::Working | TaskState::Checking | TaskState::Done
        );
    if free {
        value = value.push(
            ui::btn(look, Kind::Default, "Change")
                .size(ui::Size::Sm)
                .on_press(send(OrchUiMsg::Menu(Pick::Task(
                    run.id.clone(),
                    task.id.clone(),
                )))),
        );
    }
    field(look, "Agent", value.into())
}

fn path_chip<'a>(look: &Look, path: &str) -> Element<'a, Msg> {
    let shown = words::cut(path, 36);
    let chip = ui::chip::<Msg>(look, Tone::Neutral, shown.clone())
        .size(ui::ChipSize::Sm)
        .mono();
    if shown.ends_with('…') {
        ui::tip_on(look, chip, path.to_owned())
    } else {
        chip.into()
    }
}

fn files<'a>(look: &Look, paths: &[String]) -> Element<'a, Msg> {
    if paths.is_empty() {
        return ui::tc(look, Role::Secondary, Ink::Text3, "Nothing").into();
    }
    let mut list: Vec<Element<'a, Msg>> = paths
        .iter()
        .take(LISTED)
        .map(|path| path_chip(look, path))
        .collect();
    if paths.len() > LISTED {
        let more = format!("and {} more", paths.len() - LISTED);
        list.push(ui::tc(look, Role::Secondary, Ink::Text3, more).into());
    }
    Row::from_vec(list).spacing(SP1).wrap().into()
}

fn steps<'a>(look: &Look, task: &Task) -> Element<'a, Msg> {
    let mut list = Column::new()
        .spacing(SP2)
        .push(ui::tc(look, Role::Label, Ink::Text, "Steps"));
    let working = matches!(task.state, TaskState::Working | TaskState::Checking);
    let current = task.steps.iter().position(|s| !s.done);
    for (at, step) in task.steps.iter().enumerate().take(LISTED) {
        let live = working && current == Some(at);
        let (icon, ink) = if step.done {
            (icons::CHECK, Ink::Accent)
        } else if live {
            (icons::CIRCLE, Ink::Working)
        } else {
            (icons::MINUS, Ink::Text3)
        };
        let time = match step.took {
            Some(took) if step.done => words::span(took),
            _ if live => "now".to_owned(),
            _ => String::new(),
        };
        list = list.push(
            row![
                ui::icon_ink(look, icon, 14.0, ink),
                container(cut_text(
                    look,
                    Role::Secondary,
                    Ink::Text,
                    &step.text,
                    GOAL_SHOWN
                ))
                .width(Length::Fill),
                ui::tc(look, Role::Secondary, Ink::Text3, time),
            ]
            .spacing(SP2)
            .align_y(Alignment::Center),
        );
    }
    list.into()
}

/// "Done means": the checks, with what they answered once they ran.
fn checks<'a>(look: &Look, run: &Run, task: &Task) -> Element<'a, Msg> {
    let ran = !task.checks.is_empty();
    let head = row![
        ui::tc(look, Role::Label, Ink::Text, "Done means").width(Length::Fill),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            if ran {
                ""
            } else if run.state == RunState::Done {
                "did not run"
            } else {
                "runs when it finishes"
            }
        ),
    ]
    .align_y(Alignment::Center);
    let mut list = column![head].spacing(SP2);
    if !ran {
        let chips: Vec<Element<'a, Msg>> = run
            .checks
            .iter()
            .map(|name| {
                ui::chip::<Msg>(look, Tone::Neutral, name.clone())
                    .size(ui::ChipSize::Sm)
                    .into()
            })
            .collect();
        return if chips.is_empty() {
            list.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                "No checks were picked.",
            ))
            .into()
        } else {
            list.push(Row::from_vec(chips).spacing(SP1).wrap()).into()
        };
    }
    for check in task.checks.iter().take(LISTED) {
        let (word, tone) = if check.passed {
            ("passed", Tone::Done)
        } else {
            ("failed", Tone::Error)
        };
        list = list.push(
            ui::chip::<Msg>(look, tone, format!("{} {word}", check.name)).size(ui::ChipSize::Sm),
        );
        let output = check.output.trim();
        if !output.is_empty() {
            let lines: Vec<&str> = output.lines().collect();
            let tail = lines[lines.len().saturating_sub(8)..]
                .iter()
                .map(|line| words::cut(line, 100))
                .collect::<Vec<_>>()
                .join("\n");
            list = list.push(
                ui::tile(
                    look,
                    ui::Tile::Well,
                    ui::tc(look, Role::MonoSm, Ink::Text, tail),
                )
                .width(Length::Fill),
            );
        }
    }
    list.into()
}
