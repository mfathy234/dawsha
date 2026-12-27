//! The Last night tab: what the night did, with pictures, the clean-ups to keep or drop and the new checks.

use super::{card, columns, held, nothing, open_picture, room, run_pills, send, SIDE, WIDE};
use crate::app::factory::{Ask, FactoryMsg};
use crate::app::{App, Msg};
use crate::orch::line;
use crate::orch::words::{self, GOAL_SHOWN, NAME_SHOWN};
use crate::orch::{night, OrchUiMsg};
use crate::ui::tokens::{ICON_MD, ROW_SETTING, SP1, SP2, SP3, SP4, SP6};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Tone};
use crate::view::orch::{cut_text, morning, send as orch};
use dawsha_orchestrator::factory::{Kept, Shot, Weed};
use dawsha_orchestrator::{Run, TaskState};
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Alignment, Element, Length, Padding};

/// The most pictures and decisions the tab draws.
const SHOTS: usize = 9;
const DECISIONS: usize = 12;
/// Pictures stand three across, eight wide to five tall.
const ACROSS: usize = 3;

pub(super) fn tab<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let runs = app.factory_nights();
    let Some(run) = app.factory_night() else {
        return nothing(
            look,
            icons::CLOCK,
            "Nothing worked at night yet",
            "Choose Tonight when you start one. It works from 23:00 to 07:00.",
        );
    };
    let mut list: Vec<Element<'a, Msg>> = Vec::new();
    if let Some(question) = run.asks_person().filter(|_| run.is_open()) {
        list.push(morning::waiting(look, run, question));
    }
    list.push(see_it(app, look, run));
    if run.steps.weed || !run.weeds.is_empty() {
        list.push(weeding(look, run));
    }
    let hours = night::hours(run);
    if !hours.is_empty() {
        let bars = morning::timeline(app, look, run, &hours);
        list.push(card(look, "The night", vec![bars]));
    }
    list.push(card(
        look,
        "What was done",
        vec![morning::done(app, look, run)],
    ));
    let side: Vec<Element<'a, Msg>> = [decided(look, run), checks(look, run)]
        .into_iter()
        .flatten()
        .collect();
    column![heading(app, look, run)]
        .push(run_pills(app, look, &runs, &run.id))
        .push(columns(app, look, list, side))
        .height(Length::Fill)
        .into()
}

fn heading<'a>(app: &App, look: &Look, run: &Run) -> Element<'a, Msg> {
    let from = run.worked.iter().map(|w| w.from).min().or(run.started);
    let to = run.worked.iter().map(|w| w.to).max().or(run.ended);
    let mut sub = crate::cli::project_name(app, &run.project);
    if let (Some(from), Some(to)) = (from, to) {
        sub.push_str(&format!(", {} to {}", words::clock(from), words::clock(to)));
    }
    sub.push_str(". ");
    sub.push_str(&line::problems_line(run).unwrap_or_else(|| "Nothing is merged.".to_owned()));
    container(
        column![
            ui::tc(look, Role::Display, Ink::Text, morning::title(run)).width(Length::Fill),
            cut_text(look, Role::Body, Ink::Text3, &sub, GOAL_SHOWN * 2),
        ]
        .spacing(SP1),
    )
    .padding(Padding {
        top: SP1,
        right: SP6,
        bottom: SP3,
        left: SP6,
    })
    .into()
}

/// How tall a picture stands, from the width three of them share.
fn shot_height(app: &App) -> f32 {
    let side = if room(app) < WIDE { 0.0 } else { SIDE + SP4 };
    let list = room(app) - 2.0 * SP6 - side - 28.0;
    let each = (list - SP3 * (ACROSS as f32 - 1.0)) / ACROSS as f32;
    (each * 5.0 / 8.0).clamp(72.0, 260.0)
}

/// Pictures of the work that is in the branch. A fix that was left is not in it, so its picture is not shown here.
fn see_it<'a>(app: &App, look: &Look, run: &Run) -> Element<'a, Msg> {
    let shots: Vec<&Shot> = run
        .tasks
        .iter()
        .filter(|task| task.state == TaskState::Done)
        .flat_map(|task| task.shots.iter())
        .take(SHOTS)
        .collect();
    let mut parts: Vec<Element<'a, Msg>> = Vec::new();
    let tall = shot_height(app);
    for three in shots.chunks(ACROSS) {
        let mut line = Row::new().spacing(SP3);
        for at in 0..ACROSS {
            line = line.push(match three.get(at) {
                Some(shot) => shot_cell(app, look, run, shot, tall),
                None => Space::new().width(Length::FillPortion(1)).into(),
            });
        }
        parts.push(line.into());
    }
    if shots.is_empty() {
        let none = if run.steps.try_it {
            "No pictures were left this night."
        } else {
            "Trying each task in the app was off for this run, so there are no pictures."
        };
        parts.push(ui::tc(look, Role::Body, Ink::Text3, none).into());
    }
    let mut buttons = row![ui::btn(look, Kind::Primary, "Review the changes")
        .on_press(orch(OrchUiMsg::Review(run.id.clone())))]
    .spacing(SP2);
    if !run.findings.is_empty() {
        buttons = buttons.push(
            ui::btn(look, Kind::Default, "What was broken")
                .on_press(send(FactoryMsg::Findings(run.id.clone()))),
        );
    }
    parts.push(buttons.wrap().into());
    card(look, "See it", parts)
}

fn shot_cell<'a>(app: &App, look: &Look, run: &Run, shot: &Shot, tall: f32) -> Element<'a, Msg> {
    let picture = ui::factory::picture(
        look,
        held(app, &run.id, &shot.picture),
        tall,
        open_picture(&run.id, &shot.picture, &shot.title),
    );
    let ink = if shot.worked { Ink::Text } else { Ink::Danger };
    let mut cell = column![
        picture,
        ui::tc(
            look,
            Role::Label,
            ink,
            words::cut(&shot.title, NAME_SHOWN * 2)
        )
        .width(Length::Fill),
    ]
    .spacing(SP2)
    .width(Length::FillPortion(1));
    if !shot.worked {
        let why = match shot.note.trim() {
            "" => "Did not work".to_owned(),
            note => words::cut(note, GOAL_SHOWN),
        };
        cell = cell.push(ui::tc(look, Role::Secondary, Ink::Text3, why).width(Length::Fill));
    }
    cell.into()
}

fn weeding<'a>(look: &Look, run: &Run) -> Element<'a, Msg> {
    let head = row![
        ui::inventory::section_mark(look, icons::LEAF, Ink::Accent, false),
        ui::tc(look, Role::SectionTitle, Ink::Text, "Weeding").width(Length::Fill),
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            "Checks pass with each one"
        ),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let mut rows = Column::new().push(head);
    if run.weeds.is_empty() {
        let none = if run.is_open() {
            "Nothing yet. It weeds once the work is done, while it is still night."
        } else {
            "Nothing was found to clean up."
        };
        rows = rows
            .push(Space::new().height(SP2))
            .push(ui::tc(look, Role::Body, Ink::Text3, none));
    }
    for (at, weed) in run.weeds.iter().enumerate() {
        if at == 0 {
            rows = rows.push(Space::new().height(SP2));
        }
        rows = rows.push(ui::seam(look)).push(weed_row(look, run, weed));
    }
    ui::factory::card(look, rows).into()
}

fn weed_row<'a>(look: &Look, run: &Run, weed: &Weed) -> Element<'a, Msg> {
    let words_of = column![
        ui::tc(
            look,
            Role::Label,
            Ink::Text,
            words::cut(&weed.title, GOAL_SHOWN)
        )
        .width(Length::Fill),
        ui::tc(look, Role::Secondary, Ink::Text3, line::weed_note(weed)).width(Length::Fill),
    ]
    .width(Length::Fill);
    let mut line = row![words_of].spacing(SP2).align_y(Alignment::Center);
    let (run, id) = (run.id.clone(), weed.id.clone());
    match weed.state {
        Kept::Waiting => {
            let keep = FactoryMsg::Keep {
                run: run.clone(),
                weed: id.clone(),
            };
            let drop = FactoryMsg::Ask(Ask::DropWeed { run, weed: id });
            line = line
                .push(ui::btn(look, Kind::Default, "Keep").on_press(send(keep)))
                .push(ui::btn(look, Kind::Ghost, "Drop").on_press(send(drop)));
        }
        Kept::Kept => {
            line = line.push(ui::chip::<Msg>(look, Tone::Done, "Kept").size(ui::ChipSize::Sm));
        }
        Kept::Dropped => line = line.push(ui::line(look, Role::Body, Ink::Text3, "Dropped")),
    }
    // The strut keeps a one-line row as tall as the others.
    row![Space::new().height(Length::Fixed(ROW_SETTING)), line]
        .align_y(Alignment::Center)
        .into()
}

fn decided<'a>(look: &Look, run: &Run) -> Option<Element<'a, Msg>> {
    if run.decisions.is_empty() {
        return None;
    }
    let mut parts: Vec<Element<'a, Msg>> = Vec::new();
    for decision in run.decisions.iter().take(DECISIONS) {
        let about = decision.task.as_deref().and_then(|id| run.task(id));
        let mut text = decision.text.trim().to_owned();
        if let Some(first) = text.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        parts.push(
            ui::tc(
                look,
                Role::Body,
                Ink::Text,
                words::cut(&text, GOAL_SHOWN * 2),
            )
            .width(Length::Fill)
            .into(),
        );
        if run.is_open() {
            let name = about.map_or_else(
                || words::cut(&decision.text, 40),
                |task| words::cut(&task.title, NAME_SHOWN),
            );
            let change = ui::btn(look, Kind::Default, "Change")
                .on_press(orch(OrchUiMsg::Change(run.id.clone(), name)));
            parts.push(row![change].into());
        }
    }
    Some(card(look, "Decided alone", parts))
}

fn checks<'a>(look: &Look, run: &Run) -> Option<Element<'a, Msg>> {
    let mut parts: Vec<Element<'a, Msg>> = run
        .findings
        .iter()
        .filter_map(|finding| finding.check.as_deref())
        .filter(|check| !check.trim().is_empty())
        .take(DECISIONS)
        .map(|check| {
            row![
                ui::icon_ink(look, icons::SHIELD_CHECK, ICON_MD, Ink::Accent),
                ui::tc(look, Role::Body, Ink::Text, words::cut(check, GOAL_SHOWN))
                    .width(Length::Fill),
            ]
            .spacing(SP2)
            .align_y(Alignment::Start)
            .into()
        })
        .collect();
    if parts.is_empty() {
        return None;
    }
    let note =
        "Made from what was broken last night. It runs with the project's tests from now on.";
    parts.push(ui::tc(look, Role::Secondary, Ink::Text3, note).into());
    Some(card(look, "New checks", parts))
}
