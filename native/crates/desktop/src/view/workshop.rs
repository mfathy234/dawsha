//! The Workshop page: its heading, the 3D building and the card of the chosen worker.

use crate::app::workshop::{building, has_keys, screen as screen_of, WorkshopMsg};
use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::pane::Kind as Agent;
use crate::theme::Palette;
use crate::ui::tokens::{R_CONTROL, SP2, SP3, SP4, SP5};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use crate::workshop::facts::summary;
use crate::workshop::{stage, Room, View, Worker};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, stack, Space};
use iced::{Element, Length, Padding};

const CARD: f32 = 296.0;
/// A card with the session's screen is wider, for its lines.
const WIDE: f32 = 420.0;
/// The steps a card lists, and the lines of the screen it shows: fewer while the person only stands near.
const STEPS: usize = 6;
const LINES: usize = 12;
const GLANCE: usize = 8;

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

/// What is on the session's screen now, or None where there is nothing to read.
fn screen<'a>(app: &App, look: &Look, worker: &Worker, most: usize) -> Option<Element<'a, Msg>> {
    let lines = screen_of(app, worker.id, most);
    if lines.is_empty() {
        return None;
    }
    let room = WIDE - SP4 * 2.0 - SP3 * 2.0;
    let rows = lines.into_iter().map(|line| {
        let line = ui::fit_width(line.trim_end(), room, Role::MonoSm, None);
        Element::from(ui::line(look, Role::MonoSm, Ink::Text2, line))
    });
    let rows = iced::widget::Column::with_children(rows).width(Length::Fill);
    Some(ui::well_card(look, rows, R_CONTROL).padding(SP3).into())
}

/// Who stands before the person and what is on its screen, without a press.
fn glance<'a>(app: &App, look: &Look, worker: &Worker) -> Option<Element<'a, Msg>> {
    let screen = screen(app, look, worker, GLANCE)?;
    let name = ui::fit_width(&worker.name, WIDE - SP5 * 2.0, Role::CardTitle, None);
    let body = column![ui::line(look, Role::CardTitle, Ink::Text, name), screen].spacing(SP2);
    Some(ui::floating_card(look, body, WIDE))
}

fn card<'a>(app: &'a App, look: &Look, worker: &Worker) -> Element<'a, Msg> {
    let screen = screen(app, look, worker, LINES);
    let wide = if screen.is_some() { WIDE } else { CARD };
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
    let name = ui::fit_width(&worker.name, wide - 72.0, Role::DialogTitle, None);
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
        let words = ui::fit_width(&step.label, wide - 64.0, Role::Body, None);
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
    if let Some(screen) = screen {
        body = body.push(screen);
    }
    body = body.push(Space::new().height(Length::Fixed(0.0))).push(
        ui::btn(look, Kind::Primary, "Open session")
            .size(ui::Size::Md)
            .on_press(send(WorkshopMsg::Open(worker.id))),
    );
    ui::floating_card(look, body, wide)
}

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let (rooms, left) = building(app);
    let head = head(app, &look, &rooms, left);
    let empty = rooms.is_empty();
    let find = |id: Option<u64>| {
        let mut workers = rooms.iter().flat_map(|room| &room.desks);
        workers.find(|worker| Some(worker.id) == id).cloned()
    };
    let chosen = find(app.workshop.picked);
    let near = find(app.workshop.near.filter(|_| app.workshop.walking));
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
    let shown = match (&chosen, &near) {
        (Some(worker), _) => Some(card(app, &look, worker)),
        (None, Some(worker)) => glance(app, &look, worker),
        _ => None,
    };
    if let Some(shown) = shown {
        layers = layers.push(
            container(shown)
                .width(Length::Fill)
                .align_x(Horizontal::Right)
                .padding(SP4),
        );
    }
    column![head, layers].padding(SP2).spacing(SP2).into()
}
