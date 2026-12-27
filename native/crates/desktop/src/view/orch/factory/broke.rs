//! The Break it view of a run: what the agents that did not write the code could show going wrong.

use super::{card, columns, held, open_picture, send};
use crate::app::factory::FactoryMsg;
use crate::app::{App, Msg};
use crate::orch::line;
use crate::orch::words::{self, GOAL_SHOWN, MAX_LISTED};
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP6};
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use crate::view::orch::{agent_name, mark};
use dawsha_orchestrator::factory::{Finding, Found, Role as Part, ROUNDS_MAX};
use dawsha_orchestrator::{Run, Task};
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Padding};

/// A finding's picture beside its words.
const PICTURE: (f32, f32) = (240.0, 150.0);
/// The longest a breaker's way of trying is shown.
const WAY_SHOWN: usize = 32;

pub(super) fn tab<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let Some(run) = app.factory_run() else {
        return line_gone(look);
    };
    let mut list: Vec<Element<'a, Msg>> = run
        .findings
        .iter()
        .take(MAX_LISTED)
        .map(|finding| found(app, look, run, finding))
        .collect();
    if list.is_empty() {
        let none = match run.round {
            0 => "Nothing yet. The agents start when every task is in.",
            _ if line::breaking(run) => "They are trying it now. What they find shows here.",
            _ => "Nothing could be broken.",
        };
        list.push(ui::factory::card(look, ui::tc(look, Role::Body, Ink::Text3, none)).into());
    }
    let ends = format!(
        "Nothing new is found in a full round, or after {ROUNDS_MAX} rounds. What is still open is shown to you with \
         the pull request."
    );
    let side = vec![
        card(look, "Who is trying", breakers(app, look, run)),
        card(
            look,
            "It ends when",
            vec![ui::tc(look, Role::Body, Ink::Text, ends).into()],
        ),
    ];
    column![head(look, run), columns(app, look, list, side)]
        .height(Length::Fill)
        .into()
}

fn line_gone<'a>(look: &Look) -> Element<'a, Msg> {
    let back = ui::btn(look, Kind::Default, "Back").on_press(send(FactoryMsg::Broke(false)));
    ui::empty(
        look,
        "This run is not on the list any more",
        "",
        vec![back.into()],
    )
}

fn head<'a>(look: &Look, run: &Run) -> Element<'a, Msg> {
    let tone = if line::shown(run).next().is_some() {
        Tone::Needs
    } else {
        Tone::Neutral
    };
    let head = row![
        ui::btn(look, Kind::Ghost, "Back").on_press(send(FactoryMsg::Broke(false))),
        column![
            ui::tc(look, Role::DialogTitle, Ink::Text, "Trying to break it"),
            ui::tc(look, Role::Body, Ink::Text3, line::break_sub(run)).width(Length::Fill),
        ]
        .width(Length::Fill),
        ui::chip::<Msg>(look, tone, line::found_line(run)).size(ui::ChipSize::Sm),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    container(head)
        .padding(Padding {
            top: SP1,
            right: SP6,
            bottom: SP3,
            left: SP6,
        })
        .into()
}

fn tag<'a>(look: &Look, state: Found, waits: bool) -> Element<'a, Msg> {
    let (tone, word) = match state {
        Found::Fixing if waits => (Tone::Neutral, "Next"),
        Found::Open => (Tone::Needs, "Found"),
        Found::Fixing => (Tone::Working, "Being fixed"),
        Found::Fixed => (Tone::Done, "Fixed"),
        Found::NotShown => (Tone::Neutral, "Could not show it"),
        Found::Left => (Tone::Needs, "Still open"),
    };
    ui::chip::<Msg>(look, tone, word)
        .size(ui::ChipSize::Sm)
        .into()
}

fn found<'a>(app: &App, look: &Look, run: &Run, finding: &Finding) -> Element<'a, Msg> {
    // What could not be shown is listed quietly: it did not count.
    let (title, body) = match finding.state {
        Found::NotShown => (Ink::Text2, Ink::Text3),
        _ => (Ink::Text, Ink::Text),
    };
    let head = row![
        ui::tc(
            look,
            Role::SectionTitle,
            title,
            words::cut(&finding.title, GOAL_SHOWN)
        )
        .width(Length::Fill),
        tag(look, finding.state, line::fix_waits(run, finding)),
    ]
    .spacing(SP2)
    .align_y(Alignment::Start);
    let what = ui::tc(look, Role::Body, body, words::cut(&finding.what, 600)).width(Length::Fill);
    let mut parts = column![head].spacing(SP2);
    match finding.picture.as_deref() {
        Some(id) => {
            let picture = ui::factory::picture(
                look,
                held(app, &run.id, id),
                PICTURE.1,
                open_picture(&run.id, id, &finding.title),
            );
            parts = parts.push(
                row![container(picture).width(Length::Fixed(PICTURE.0)), what]
                    .spacing(SP4)
                    .align_y(Alignment::Start),
            );
        }
        None => parts = parts.push(what),
    }
    if !finding.steps.trim().is_empty() {
        parts = parts.push(ui::factory::steps(
            look,
            words::cut_lines(&words::step_lines(&finding.steps), 1200),
        ));
    }
    let note = line::finding_note(run, finding);
    parts = parts.push(ui::tc(look, Role::Secondary, Ink::Text3, note).width(Length::Fill));
    ui::factory::card(look, parts).into()
}

/// The agents of the newest round of trying.
fn breakers<'a>(app: &App, look: &Look, run: &Run) -> Vec<Element<'a, Msg>> {
    let all: Vec<&Task> = run
        .tasks
        .iter()
        .filter(|task| task.role == Part::Break)
        .collect();
    let newest = format!("break-{}-", run.round.max(1));
    let of_round: Vec<&Task> = all
        .iter()
        .copied()
        .filter(|task| task.id.starts_with(&newest))
        .collect();
    let shown = if of_round.is_empty() { all } else { of_round };
    if shown.is_empty() {
        let none = "Nobody yet. They start when every task is in.";
        return vec![ui::tc(look, Role::Body, Ink::Text3, none).into()];
    }
    shown
        .into_iter()
        .take(4)
        .map(|task| {
            // The card already says that they try to break it.
            let way = task.title.strip_prefix("Break it as ");
            let way = crate::delivery_detail::capitalize(way.unwrap_or(&task.title));
            row![
                mark(app, look, &task.agent),
                ui::tc(look, Role::Body, Ink::Text, agent_name(app, &task.agent))
                    .width(Length::Fill),
                ui::line(look, Role::Body, Ink::Text3, words::cut(&way, WAY_SHOWN)),
            ]
            .spacing(SP2)
            .align_y(Alignment::Center)
            .into()
        })
        .collect()
}
