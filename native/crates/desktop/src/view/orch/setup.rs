//! The start dialog: the goal, the three agents, the checks, when, and whether to be asked.

use super::{cut_text, send};
use crate::app::start_chat::installed;
use crate::app::{App, Msg};
use crate::model_list::{full_name, kind_of, short_name};
use crate::orch::words::NAME_SHOWN;
use crate::orch::{Extra, OrchUiMsg, Pick, SetupForm, Slot};
use crate::ui::tokens::{SP1, SP2, SP3, SP4};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Tone};
use dawsha_models::Model;
use dawsha_orchestrator::When;
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Alignment, Element, Length};

const WIDTH: f32 = 640.0;
const GOAL_HEIGHT: f32 = 88.0;
/// The tallest the list of models gets.
const MODELS_HEIGHT: f32 = 200.0;
/// The dialog's height without its scrolling middle.
const AROUND: f32 = 150.0;

pub(super) fn layer<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let form = app.orch.setup.as_ref()?;
    let card = ui::dialog_card(
        look,
        WIDTH.min(app.window.width - 32.0),
        content(app, look, form),
    );
    Some(ui::dialog_layer(look, card))
}

fn content<'a>(app: &'a App, look: &Look, form: &'a SetupForm) -> Element<'a, Msg> {
    let project = crate::recent::label(&form.project);
    let title = row![
        container(cut_text(
            look,
            Role::CardTitle,
            Ink::Text,
            &format!("Start an Orchestrator for {project}"),
            NAME_SHOWN * 2
        ))
        .width(Length::Fill),
        ui::icon_btn(
            look,
            icons::CLOSE,
            "Close",
            ui::IconSize::Sm,
            false,
            Some(send(OrchUiMsg::SetupCancel))
        ),
    ]
    .align_y(Alignment::Center);
    let goal = column![
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "What should be finished at the end?"
        ),
        crate::ui::field::send_box(
            look,
            &form.goal,
            crate::orch::GOAL_ID,
            |action| send(OrchUiMsg::SetupGoal(action)),
            send(OrchUiMsg::SetupStart),
            GOAL_HEIGHT
        ),
    ]
    .spacing(SP2);
    let checks: Element<'a, Msg> = if form.checks.is_empty() {
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            match form.folder {
                None => "Looking…",
                Some(_) => "None found",
            },
        )
        .into()
    } else {
        let chips: Vec<Element<'a, Msg>> = form
            .checks
            .iter()
            .enumerate()
            .map(|(at, (name, on))| {
                let tone = if *on { Tone::Done } else { Tone::Muted };
                let mut chip = ui::chip(look, tone, crate::orch::words::cut(name, 24))
                    .size(ui::ChipSize::Md)
                    .on_press(send(OrchUiMsg::SetupCheck(at)));
                chip = chip.icon(if *on { icons::CHECK } else { icons::PLUS });
                chip.into()
            })
            .collect();
        container(Row::from_vec(chips).spacing(SP2).wrap())
            .max_width(260.0)
            .into()
    };
    let when = ui::segmented(
        look,
        ui::SegStyle::Quiet,
        false,
        vec![
            ui::segment(
                "Now",
                form.when == When::Now,
                send(OrchUiMsg::SetupWhen(When::Now)),
            ),
            ui::segment(
                "Tonight",
                form.when == When::Tonight,
                send(OrchUiMsg::SetupWhen(When::Tonight)),
            ),
        ],
    );
    let ask = ui::switch::switch(look, form.ask, |on| send(OrchUiMsg::SetupAsk(on)));
    let mut rows = Column::new()
        .spacing(SP3)
        .push(goal)
        .push(ui::seam(look))
        .push(line(
            look,
            "When",
            "Tonight: 23:00 to 07:00, and it carries on after a usage limit.",
            when,
        ));
    for (slot, name, hint) in [
        (
            Slot::Planner,
            "Plans and decides",
            "Splits the work, answers the other agents, checks results.",
        ),
        (
            Slot::Small,
            "Small tasks",
            "Tests, translations, one-file edits.",
        ),
        (
            Slot::Hard,
            "Hard tasks and review",
            "Used only when a task needs it.",
        ),
    ] {
        rows =
            rows.push(ui::seam(look))
                .push(line(look, name, hint, picker(app, look, form, slot)));
        if app.orch.menu == Some(Pick::Setup(slot)) {
            rows = rows.push(models(app, look, form, slot));
        }
    }
    rows = rows
        .push(ui::seam(look))
        .push(line(
            look,
            "Done means",
            "These run after every task. Work that fails goes back.",
            checks,
        ))
        .push(ui::seam(look))
        .push(line(
            look,
            "Ask me when there is no rule",
            "Off: it decides alone and lists what it decided.",
            ask.into(),
        ));
    for (extra, name, hint) in steps(form) {
        rows =
            rows.push(ui::seam(look))
                .push(line(look, name, hint, step_switch(look, form, extra)));
    }
    rows = rows.push(ui::seam(look));
    let room = (app.window.height - AROUND - 40.0).max(160.0);
    let middle = ui::scroll_fit(look, rows, room);
    let blocked = form.blocked();
    let note: Element<'a, Msg> = match &form.folder {
        Some(Err(_)) => ui::tc(
            look,
            Role::Secondary,
            Ink::Danger,
            blocked.clone().unwrap_or_default(),
        )
        .width(Length::Fill)
        .into(),
        _ if !form.has_agent => ui::tc(
            look,
            Role::Secondary,
            Ink::Danger,
            blocked.clone().unwrap_or_default(),
        )
        .width(Length::Fill)
        .into(),
        _ => ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "Each task gets its own worktree. Your open files stay as they are.",
        )
        .width(Length::Fill)
        .into(),
    };
    let footer = row![
        note,
        ui::btn(look, Kind::Default, "Cancel").on_press(send(OrchUiMsg::SetupCancel)),
        ui::btn(look, Kind::Primary, "Make the plan")
            .on_press_maybe(blocked.is_none().then(|| send(OrchUiMsg::SetupStart))),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    column![title, middle, footer].spacing(SP4).into()
}

/// The three steps after a task's checks, with what each costs in a sentence.
fn steps(form: &SetupForm) -> [(Extra, &'static str, &'static str); 3] {
    let weed = match form.when {
        When::Tonight => "At night only, up to 5 small clean-ups. You keep or drop each.",
        When::Now => "At night only. Choose Tonight above to use it.",
    };
    [
        (
            Extra::TryIt,
            "Try each task in the app",
            "Leaves a picture of every result.",
        ),
        (
            Extra::BreakIt,
            "Break it before I see it",
            "Two agents that did not write the code, up to 3 rounds.",
        ),
        (Extra::Weed, "Weed while it is quiet", weed),
    ]
}

/// A step's switch. Weeding cannot be switched while the run starts now.
fn step_switch<'a>(look: &Look, form: &SetupForm, extra: Extra) -> Element<'a, Msg> {
    let on = form.step(extra);
    if extra == Extra::Weed && form.when == When::Now {
        return ui::switch::switch_maybe(look, on, None).into();
    }
    ui::switch::switch(look, on, move |on| send(OrchUiMsg::SetupStep(extra, on))).into()
}

fn line<'a>(
    look: &Look,
    name: &'static str,
    hint: &'static str,
    control: Element<'a, Msg>,
) -> Element<'a, Msg> {
    row![
        column![
            ui::tc(look, Role::Label, Ink::Text, name),
            ui::tc(look, Role::Secondary, Ink::Text2, hint),
        ]
        .spacing(2)
        .width(Length::Fill),
        control
    ]
    .spacing(SP3)
    .align_y(Alignment::Center)
    .into()
}

fn picker<'a>(app: &App, look: &Look, form: &SetupForm, slot: Slot) -> Element<'a, Msg> {
    let model = form.model(slot);
    let face = row![
        super::super::chat_picker::mark(app, look, model.maker),
        ui::tc(
            look,
            Role::Label,
            Ink::Text,
            crate::orch::words::cut(&short_name(model), 24)
        ),
        ui::icon_ink(look, icons::CHEVRON_DOWN, 13.0, Ink::Text2),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center)
    .padding([SP1, SP2]);
    ui::content_button(
        look,
        Kind::Default,
        face,
        send(OrchUiMsg::Menu(Pick::Setup(slot))),
    )
}

/// The models of the agents that are installed, the ones on this PC included.
fn models<'a>(app: &App, look: &Look, form: &SetupForm, slot: Slot) -> Element<'a, Msg> {
    let chosen = form.model(slot);
    let list: Vec<Model> = app
        .models
        .now()
        .models
        .into_iter()
        .filter(|model| installed(app, kind_of(model.maker)))
        .collect();
    let mut items = Column::new().spacing(2);
    for model in list {
        let on = model.maker == chosen.maker && model.id == chosen.id;
        let face = row![
            super::super::chat_picker::mark(app, look, model.maker),
            container(ui::line(
                look,
                Role::Body,
                Ink::Text,
                crate::orch::words::cut(&full_name(&model), NAME_SHOWN)
            ))
            .width(Length::Fill),
            if on {
                ui::icon_ink(look, icons::CHECK, 14.0, Ink::Accent)
            } else {
                Space::new().width(Length::Fixed(14.0)).into()
            }
        ]
        .spacing(SP2)
        .align_y(Alignment::Center)
        .padding([SP1, SP2]);
        items = items.push(ui::content_button(
            look,
            Kind::Ghost,
            face,
            send(OrchUiMsg::SetupModel(slot, Box::new(model))),
        ));
    }
    ui::tile(
        look,
        ui::Tile::Well,
        ui::scroll_fit(look, items, MODELS_HEIGHT),
    )
    .width(Length::Fill)
    .into()
}
