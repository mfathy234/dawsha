//! The Work tab: how far the run is, what runs now and next, and the project's rules.

use super::{chip, cut_text, mark, send};
use crate::app::{App, Msg};
use crate::orch::words::{self, GOAL_SHOWN, MAX_LISTED, NAME_SHOWN};
use crate::orch::{Confirm, OrchUiMsg};
use crate::ui::tokens::{SP1, SP2, SP3};
use crate::ui::{self, icons, BarSize, Ink, Kind, Level, Look, Role};
use dawsha_orchestrator::{Run, TaskState};
use iced::widget::{column, container, row, Column};
use iced::{Alignment, Element, Length};

const RULE_ID: &str = "orchestrator-rule";
/// Project rules listed at most.
const RULES: usize = 40;

/// What the Work tab shows: all the work, or the one task picked in it.
pub(in crate::view) fn tab_body<'a>(
    app: &'a App,
    p: crate::theme::Palette,
    run: &'a Run,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let picked = app
        .orch
        .task
        .as_ref()
        .filter(|(of, _)| *of == run.id)
        .and_then(|(_, task)| run.task(task));
    match picked {
        Some(task) => super::task::body(app, &look, run, task),
        None => all_work(app, &look, run),
    }
}

fn now_millis() -> i64 {
    crate::services::now_millis()
}

fn all_work<'a>(app: &'a App, look: &Look, run: &'a Run) -> Element<'a, Msg> {
    let (done, all) = run.progress();
    let now = now_millis();
    let when = match (run.state, run.started, run.ended) {
        (_, Some(from), Some(to)) => format!("Took {}", words::span(to - from)),
        (_, Some(from), None) => format!("Started {} ago", words::span(now - from)),
        _ => "Not started".to_owned(),
    };
    let head = row![
        ui::tc(
            look,
            Role::DialogTitle,
            Ink::Text,
            if all == 0 {
                "No plan yet".to_owned()
            } else {
                format!("{done} of {all} done")
            }
        )
        .width(Length::Fill),
        ui::tc(look, Role::Secondary, Ink::Text3, when),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let mut body = column![head].spacing(SP2);
    if all > 0 {
        let part = done as f32 / all as f32;
        body = body.push(ui::bar(look, Some(part), BarSize::Sm, Level::Normal, false));
    }

    let listed: Vec<usize> = (0..run.tasks.len().min(MAX_LISTED)).collect();
    let group = |wanted: fn(&TaskState) -> bool| -> Vec<usize> {
        listed
            .iter()
            .copied()
            .filter(|&at| wanted(&run.tasks[at].state))
            .collect()
    };
    let running = group(|s| matches!(s, TaskState::Working | TaskState::Checking));
    let trouble = group(|s| {
        matches!(
            s,
            TaskState::Failed | TaskState::Stopped | TaskState::Limited { .. }
        )
    });
    let next = group(|s| matches!(s, TaskState::Waiting | TaskState::NeedsAnswer { .. }));
    for (title, tasks) in [("Now", running), ("Needs a look", trouble), ("Next", next)] {
        if tasks.is_empty() {
            continue;
        }
        body = body.push(ui::tc(look, Role::Label, Ink::Text, title));
        for at in tasks {
            body = body.push(task_row(app, look, run, at, now));
        }
    }
    let finished = group(|s| *s == TaskState::Done);
    if !finished.is_empty() {
        let open = app.orch.finished_open;
        let word = if open { "Hide" } else { "Show" };
        body = body.push(
            ui::btn(
                look,
                Kind::Ghost,
                format!("{word} {} finished", finished.len()),
            )
            .size(ui::Size::Sm)
            .icon(if open {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            })
            .on_press(send(OrchUiMsg::ToggleFinished)),
        );
        if open {
            for at in finished {
                body = body.push(task_row(app, look, run, at, now));
            }
        }
    }
    body = body.push(ui::seam(look)).push(rules(app, look, run));
    if run.is_open() {
        body = body.push(
            ui::btn(look, Kind::DangerQuiet, "End the run")
                .size(ui::Size::Sm)
                .on_press(send(OrchUiMsg::Ask(Confirm::End {
                    run: run.id.clone(),
                }))),
        );
    } else {
        body = body.push(
            ui::btn(look, Kind::Ghost, "Remove from the list")
                .size(ui::Size::Sm)
                .on_press(send(OrchUiMsg::Ask(Confirm::Dismiss {
                    run: run.id.clone(),
                }))),
        );
    }
    body.spacing(SP3).width(Length::Fill).into()
}

fn task_row<'a>(app: &App, look: &Look, run: &Run, at: usize, now: i64) -> Element<'a, Msg> {
    let task = &run.tasks[at];
    let note = words::task_note(run, at, now);
    // Each line ends in "…" at the width the panel has now, never cut off mid letter.
    let (title, look_at) = (words::cut(&task.title, NAME_SHOWN), *look);
    let words_of = iced::widget::responsive(move |size| {
        let fit = |words: &str, role| ui::fit_width(words, size.width, role, None);
        column![
            ui::line(&look_at, Role::Body, Ink::Text, fit(&title, Role::Body)),
            ui::line(
                &look_at,
                Role::Secondary,
                Ink::Text3,
                fit(&note, Role::Secondary)
            ),
        ]
        .width(Length::Fill)
        .spacing(2)
        .into()
    })
    .height(Length::Shrink);
    let face = row![
        mark(app, look, &task.agent),
        container(words_of).width(Length::Fill).clip(true),
        chip(look, &words::task_badge(run, task)),
    ]
    .spacing(SP2)
    .align_y(Alignment::Start)
    .padding([SP1, 0.0]);
    let button = ui::content_button(
        look,
        Kind::Ghost,
        face,
        send(OrchUiMsg::ShowTask(run.id.clone(), Some(task.id.clone()))),
    );
    if task.title.chars().count() > NAME_SHOWN {
        ui::tip_on(look, button, words::cut(&task.title, GOAL_SHOWN))
    } else {
        button
    }
}

fn rules<'a>(app: &'a App, look: &Look, run: &'a Run) -> Element<'a, Msg> {
    let head = row![
        ui::tc(look, Role::Label, Ink::Text, "Project rules").width(Length::Fill),
        ui::btn(look, Kind::Ghost, "Add a rule")
            .size(ui::Size::Sm)
            .icon(icons::PLUS)
            .on_press(send(OrchUiMsg::AddRule)),
    ]
    .align_y(Alignment::Center);
    let mut list = Column::new().spacing(SP2).push(head);
    if let Some(draft) = &app.orch.rule_draft {
        let save = send(OrchUiMsg::SaveRule(run.project.clone()));
        let field = ui::field(look, "One rule for this project", draft.clone())
            .id(iced::widget::Id::new(RULE_ID))
            .on_input(|text| send(OrchUiMsg::RuleText(text)))
            .on_submit(save.clone());
        list = list.push(
            row![
                container(field).width(Length::Fill),
                ui::btn(look, Kind::Primary, "Add")
                    .size(ui::Size::Sm)
                    .on_press_maybe((!draft.trim().is_empty()).then_some(save)),
            ]
            .spacing(SP2)
            .align_y(Alignment::Center),
        );
    }
    let rules = app.orch_rules(&run.project);
    if rules.is_empty() {
        list = list.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "No rules yet. Answers you keep are listed here.",
        ));
    }
    for rule in rules.iter().take(RULES) {
        let remove = ui::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Remove this rule",
            ui::IconSize::Sm,
            false,
            Some(send(OrchUiMsg::Ask(Confirm::RemoveRule {
                project: run.project.clone(),
                text: rule.clone(),
            }))),
        );
        list = list.push(
            row![
                container(cut_text(
                    look,
                    Role::Secondary,
                    Ink::Text,
                    rule,
                    GOAL_SHOWN * 2
                ))
                .width(Length::Fill),
                remove
            ]
            .spacing(SP2)
            .align_y(Alignment::Center),
        );
    }
    list.into()
}
