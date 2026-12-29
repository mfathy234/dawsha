//! The Workshop page: its heading, the 3D building and the card of the chosen worker.

use crate::app::workshop::{building, has_keys, WorkshopMsg};
use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::pane::Kind as Agent;
use crate::theme::Palette;
use crate::ui::tokens::{SP2, SP3, SP4, SP5};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use crate::workshop::facts::summary;
use crate::workshop::{stage, Room, View, Worker};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, stack, Space};
use iced::{Element, Length, Padding};

const CARD: f32 = 296.0;
/// The steps a card lists.
const STEPS: usize = 6;

fn send(message: WorkshopMsg) -> Msg {
    Msg::Workshop(message)
}

fn head<'a>(app: &App, look: &Look, rooms: &[Room], left: usize) -> Element<'a, Msg> {
    let (needs, rest) = summary(rooms, left);
    let mut words = row![ui::t(look, Role::PageTitle, "Workshop")]
        .spacing(SP4)
        .align_y(Vertical::Center);
    let mut line = row![].align_y(Vertical::Center);
    if let Some(needs) = needs {
        let comma = if rest.is_empty() { "" } else { ", " };
        line = line.push(ui::line(
            look,
            Role::Body,
            Ink::Needs,
            format!("{needs}{comma}"),
        ));
    }
    words = words.push(line.push(ui::line(look, Role::Body, Ink::Text2, rest)));
    let walking = app.workshop.walking;
    let walk = ui::btn(
        look,
        Kind::Primary,
        if walking { "Leave" } else { "Walk inside" },
    )
    .size(ui::Size::Md)
    .on_press(send(WorkshopMsg::Walk(!walking)));
    let mut actions = row![ui::btn(look, Kind::Ghost, "Reset view")
        .size(ui::Size::Md)
        .on_press(send(WorkshopMsg::Reset))]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if !rooms.is_empty() {
        actions = actions.push(walk);
    }
    row![container(words).width(Length::Fill).clip(true), actions]
        .spacing(SP3)
        .align_y(Vertical::Center)
        .padding(Padding::from([SP2, SP2]))
        .into()
}

fn doing(worker: &Worker) -> &'static str {
    match worker.state {
        _ if worker.limited => "Waits for its usage limit",
        State::Needs => "Needs you",
        State::Working => "Working",
        State::Done => "Finished",
        State::Idle | State::Exited => "Resting",
    }
}

fn agent(kind: Agent) -> &'static str {
    match kind {
        Agent::Claude => "Claude",
        Agent::Codex => "Codex",
        Agent::Antigravity => "Antigravity",
        Agent::Shell => "Terminal",
    }
}

fn card<'a>(app: &'a App, look: &Look, worker: &Worker) -> Element<'a, Msg> {
    let close = ui::icon_btn(
        look,
        icons::CLOSE,
        "Close",
        IconSize::Sm,
        false,
        Some(send(WorkshopMsg::Stage(crate::workshop::StageMsg::Pick(
            None,
        )))),
    );
    let name = ui::fit_width(&worker.name, CARD - 72.0, Role::DialogTitle, None);
    let title = row![
        container(ui::line(look, Role::DialogTitle, Ink::Text, name)).width(Length::Fill),
        close
    ]
    .align_y(Vertical::Center);
    let mut line = format!("{}. {}.", agent(worker.kind), doing(worker));
    if worker.helpers > 0 {
        let many = if worker.helpers == 1 { "" } else { "s" };
        line = format!("{line} {} helper{many} at work.", worker.helpers);
    }
    let mut body = column![title, ui::line(look, Role::Body, Ink::Text2, line)].spacing(SP2);
    if worker.state == State::Needs && !worker.limited {
        let words = "It waits for your answer. Open the session to read all of what it asks.";
        body = body.push(ui::tc(look, Role::Body, Ink::Needs, words).width(Length::Fill));
    }
    let session = dawsha_core::ids::SessionId(worker.id);
    let steps = app.todo_plans.get(&session).map_or(&[][..], Vec::as_slice);
    // The list opens at the step it is on, with the one before it.
    let on = steps.iter().take_while(|s| s.status == "completed").count();
    let from = on.saturating_sub(1).min(steps.len().saturating_sub(STEPS));
    for step in steps.iter().skip(from).take(STEPS) {
        let done = step.status == "completed";
        let ink = if done { Ink::Text3 } else { Ink::Text };
        let words = ui::fit_width(&step.label, CARD - 64.0, Role::Body, None);
        let mark = if done {
            icons::CHECK
        } else {
            icons::CHEVRON_RIGHT
        };
        body = body.push(
            row![
                ui::icon_ink(look, mark, 12.0, ink),
                ui::line(look, Role::Body, ink, words)
            ]
            .spacing(SP2)
            .align_y(Vertical::Center),
        );
    }
    let more = steps.len().saturating_sub(from + STEPS);
    if more > 0 {
        body = body.push(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{more} more"),
        ));
    }
    body = body.push(Space::new().height(Length::Fixed(0.0))).push(
        ui::btn(look, Kind::Primary, "Open session")
            .size(ui::Size::Md)
            .on_press(send(WorkshopMsg::Open(worker.id))),
    );
    ui::floating_card(look, body, CARD)
}

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let (rooms, left) = building(app);
    let head = head(app, &look, &rooms, left);
    let empty = rooms.is_empty();
    let picked = app.workshop.picked;
    let chosen = rooms
        .iter()
        .flat_map(|room| &room.desks)
        .find(|worker| Some(worker.id) == picked)
        .cloned();
    let view = View {
        rooms,
        day: look.light,
        still: app.reduced_motion,
        picked: chosen.as_ref().map(|worker| worker.id),
        walking: app.workshop.walking && !empty,
        keys: has_keys(app),
        resets: app.workshop.resets,
    };
    let mut layers = stack![].width(Length::Fill).height(Length::Fill);
    layers = layers.push(stage(view, |said| send(WorkshopMsg::Stage(said))));
    if empty {
        let start = column![
            ui::line(&look, Role::DialogTitle, Ink::Text, "Nobody is in yet"),
            ui::line(
                &look,
                Role::Body,
                Ink::Text2,
                "Start an agent and it takes a desk here."
            ),
            ui::btn(&look, Kind::Primary, "New session")
                .size(ui::Size::Md)
                .on_press(Msg::ToggleNew),
        ]
        .spacing(SP3)
        .width(Length::Fill)
        .align_x(Horizontal::Center);
        let note = container(ui::floating_card(&look, start, CARD + 40.0));
        layers = layers.push(note.center_x(Length::Fill).padding(Padding::ZERO.top(SP5)));
    }
    if let Some(worker) = chosen {
        layers = layers.push(
            container(card(app, &look, &worker))
                .width(Length::Fill)
                .align_x(Horizontal::Right)
                .padding(SP4),
        );
    }
    column![head, layers].padding(SP2).spacing(SP2).into()
}
