//! "Switch at a limit" on screen: the order dialog, the question before a switch, the banner of a task that moved and
//! its handover. Nothing here starts or stops anything.

use super::orch::mark;
use crate::app::limit_switch::{LimitSwitchMsg, Offer, Suggestion};
use crate::app::{App, Msg};
use crate::limit_switch::{moment, went_along, How, Item, KNOWN};
use crate::orch::words;
use crate::theme::Palette;
use crate::ui::button::IconSize;
use crate::ui::tokens::{SP2, SP3, SP4, SP6};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Tone};
use dawsha_orchestrator::{moves, Agent, Run};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length, Padding};

const ORDER_WIDTH: f32 = 600.0;
const HANDOVER_WIDTH: f32 = 640.0;
const HANDOVER_HEIGHT: f32 = 360.0;
const TOAST_WIDTH: f32 = 380.0;
/// Under this width the banner's buttons go below its words.
const NARROW: f32 = 760.0;
const NUMBER: f32 = 14.0;

fn send(message: LimitSwitchMsg) -> Msg {
    Msg::LimitSwitch(message)
}

fn agent(kind: &str) -> Agent {
    Agent {
        kind: kind.to_owned(),
        model: None,
    }
}

pub(super) fn layers(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    let look = Look::new(p);
    let state = &app.limit_switch;
    let mut layers = Vec::new();
    if let Some(offer) = state.offers.first() {
        layers.push(toast(app, &look, offer));
    }
    if state.dialog {
        layers.push(ui::dialog_layer(&look, order(app, &look)));
    }
    if let Some((title, text)) = &state.handover {
        layers.push(ui::dialog_layer(&look, handover(&look, title, text)));
    }
    layers
}

/// The question before a switch, at the foot of the window; the rest stays usable.
fn toast<'a>(app: &App, look: &Look, offer: &Offer) -> Element<'a, Msg> {
    let head = row![
        mark(app, look, &agent(&offer.from_kind)),
        ui::tc(look, Role::CardTitle, Ink::Text, offer.title.clone()).width(Length::Fill),
        ui::line(look, Role::Secondary, Ink::Text3, "now"),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let go = ui::btn(look, Kind::Primary, offer.go.clone())
        .on_press(send(LimitSwitchMsg::GoOn(offer.subject.clone())));
    let wait = ui::btn(look, Kind::Default, offer.wait.clone())
        .on_press(send(LimitSwitchMsg::Wait(offer.subject.clone())));
    let body = column![
        head,
        ui::tc(look, Role::Body, Ink::Text, offer.body.clone()).width(Length::Fill),
        row![go, wait].spacing(SP2).wrap(),
    ]
    .spacing(SP3);
    container(ui::dialog_card(look, TOAST_WIDTH, body))
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(SP4)
        .into()
}

fn order<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let settings = &app.settings.limit_switch;
    let close = ui::icon_btn(
        look,
        icons::CLOSE,
        "Close",
        IconSize::Md,
        false,
        Some(send(LimitSwitchMsg::Close)),
    );
    let head = row![
        ui::tc(
            look,
            Role::DialogTitle,
            Ink::Text,
            "When an agent reaches its limit"
        )
        .width(Length::Fill),
        close,
    ]
    .align_y(Alignment::Center);
    let mut body = column![
        head,
        ui::tc(
            look,
            Role::Body,
            Ink::Text3,
            "Its task goes to the next one down that has room and can do that kind of work."
        )
        .width(Length::Fill),
    ]
    .spacing(SP3);
    if let Some(suggestion) = &app.limit_switch.suggestion {
        body = body.push(suggested(app, look, suggestion));
    }
    let count = settings.order.len();
    let rows = settings
        .order
        .iter()
        .enumerate()
        .map(|(at, item)| entry(app, look, at, count, *item));
    let how = |name: &str, how: How| {
        ui::segment(name, settings.how == how, send(LimitSwitchMsg::How(how)))
    };
    let helpers = row![
        column![
            ui::tc(
                look,
                Role::Body,
                Ink::Text,
                "Helpers and Orchestrator tasks"
            ),
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                "Helpers an agent starts inside its own session stay with that agent."
            ),
        ]
        .width(Length::Fill),
        ui::segmented(
            look,
            ui::SegStyle::Quiet,
            false,
            vec![how("Switch", How::Switch), how("Ask me", How::Ask)],
        ),
    ]
    .spacing(SP3)
    .align_y(Alignment::Center);
    let own = row![
        column![
            ui::tc(look, Role::Body, Ink::Text, "Sessions I started myself"),
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                "These always ask, because you chose that agent."
            ),
        ]
        .width(Length::Fill),
        ui::chip(look, Tone::Neutral, "Always ask"),
    ]
    .spacing(SP3)
    .align_y(Alignment::Center);
    let done = ui::btn(look, Kind::Primary, "Done").on_press(send(LimitSwitchMsg::Close));
    let body = body
        .push(Column::with_children(rows))
        .push(helpers)
        .push(own)
        .push(container(done).align_right(Length::Fill));
    ui::dialog_card(look, ORDER_WIDTH.min(app.sessions_room().max(320.0)), body)
}

fn entry<'a>(app: &App, look: &Look, at: usize, count: usize, item: Item) -> Element<'a, Msg> {
    let known = item.about();
    let ink = if item.on { Ink::Text } else { Ink::Text3 };
    let arrow = |icon, tip: &'static str, up: bool, can: bool| {
        let press = can.then(|| send(LimitSwitchMsg::Shift(at, up)));
        ui::icon_btn(look, icon, tip, IconSize::Md, false, press)
    };
    row![
        ui::line(look, Role::Secondary, Ink::Text3, (at + 1).to_string())
            .width(Length::Fixed(NUMBER)),
        mark(app, look, &agent(known.kind)),
        column![
            ui::tc(look, Role::Label, ink, known.name),
            ui::tc(look, Role::Secondary, Ink::Text3, known.does),
        ]
        .width(Length::Fill),
        arrow(icons::ARROW_UP, "Move up", true, at > 0),
        arrow(icons::ARROW_DOWN, "Move down", false, at + 1 < count),
        ui::switch::switch(look, item.on, move |on| send(LimitSwitchMsg::Turn(at, on))),
    ]
    .spacing(SP3)
    .padding(Padding::from([7.0, 0.0]))
    .align_y(Alignment::Center)
    .into()
}

/// Another order a session suggests; nothing changes until Use is pressed.
fn suggested<'a>(app: &App, look: &Look, suggestion: &Suggestion) -> Element<'a, Msg> {
    let names: Vec<&str> = suggestion
        .order
        .iter()
        .filter_map(|at| KNOWN.get(*at).map(|k| k.name))
        .collect();
    let from = crate::cli::project_name(app, &suggestion.project);
    let mut words = column![ui::tc(
        look,
        Role::Label,
        Ink::Text,
        format!("A session in {from} suggests: {}", names.join(", then "))
    )
    .width(Length::Fill)]
    .spacing(SP2);
    if !suggestion.why.is_empty() {
        words = words.push(
            ui::tc(look, Role::Secondary, Ink::Text2, suggestion.why.clone()).width(Length::Fill),
        );
    }
    let buttons = row![
        ui::btn(look, Kind::Default, "Use").on_press(send(LimitSwitchMsg::UseSuggestion)),
        ui::btn(look, Kind::Ghost, "Dismiss").on_press(send(LimitSwitchMsg::DismissSuggestion)),
    ]
    .spacing(SP2);
    ui::factory::card(look, words.push(buttons)).into()
}

fn handover<'a>(look: &Look, title: &str, text: &str) -> Element<'a, Msg> {
    let words = ui::tc(look, Role::Body, Ink::Text2, text.to_owned()).width(Length::Fill);
    let done = ui::btn(look, Kind::Primary, "Done").on_press(send(LimitSwitchMsg::Handover(None)));
    let body = column![
        ui::tc(look, Role::DialogTitle, Ink::Text, title.to_owned()).width(Length::Fill),
        container(ui::scroll(look, words)).height(Length::Fixed(HANDOVER_HEIGHT)),
        container(done).align_right(Length::Fill),
    ]
    .spacing(SP3);
    ui::dialog_card(look, HANDOVER_WIDTH, body)
}

/// The "Switch order" button of the Orchestrator's page.
pub(super) fn order_button<'a>(look: &Look) -> Element<'a, Msg> {
    ui::btn(look, Kind::Default, "Switch order")
        .on_press(send(LimitSwitchMsg::Open))
        .into()
}

/// "Card in Arabic moved from Luna to Sonnet.", for the newest move of the run that still holds.
pub(super) fn banner<'a>(app: &App, look: &Look, run: &Run, room: f32) -> Option<Element<'a, Msg>> {
    let moved = run.moves.iter().rev().find(|moved| {
        run.is_open()
            && run
                .task(&moved.task)
                .is_some_and(|task| task.agent == moved.to)
            && moves::last(run, &moved.task) == Some(*moved)
    })?;
    let task = run.task(&moved.task)?;
    let title = words::cut(&task.title, words::NAME_SHOWN);
    let now = crate::services::now_millis();
    let at = moment(moved.at, now, &chrono::Local);
    let marks = row![
        mark(app, look, &moved.from),
        ui::icon_ink(look, icons::CHEVRON_RIGHT, ui::tokens::ICON_SM, Ink::Text3),
        mark(app, look, &moved.to),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let said = column![
        ui::tc(
            look,
            Role::CardTitle,
            Ink::Text,
            format!(
                "{title} moved from {} to {}.",
                moved.from_name, moved.to_name
            )
        )
        .width(Length::Fill),
        ui::tc(
            look,
            Role::Body,
            Ink::Text3,
            format!(
                "{} reached its limit {at}. {}",
                moved.from_name,
                went_along(moved.files)
            )
        )
        .width(Length::Fill),
    ]
    .width(Length::Fill);
    let shown = (format!("{title}: the handover"), moved.handover.clone());
    let buttons = row![
        ui::btn(look, Kind::Default, "See the handover")
            .on_press(send(LimitSwitchMsg::Handover(Some(shown)))),
        ui::btn(look, Kind::Ghost, "Change").on_press(send(LimitSwitchMsg::Open)),
    ]
    .spacing(SP2);
    let words = row![marks, said].spacing(SP4).align_y(Alignment::Center);
    let face: Element<'a, Msg> = if room < NARROW {
        column![words, buttons].spacing(SP2).into()
    } else {
        row![words, Space::new().width(SP2), buttons]
            .spacing(SP2)
            .align_y(Alignment::Center)
            .into()
    };
    Some(
        container(ui::factory::card(look, face))
            .padding(Padding {
                top: SP4,
                right: SP6,
                bottom: 0.0,
                left: SP6,
            })
            .into(),
    )
}
