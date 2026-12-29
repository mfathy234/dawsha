//! The Workshop page: its heading, the 3D building and the card of the chosen worker.

use super::terminal::sized_line;
use crate::app::workshop::{building, has_keys, screen as screen_of, WorkshopMsg};
use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::pane::Kind as Agent;
use crate::theme::Palette;
use crate::ui::bar::thin;
use crate::ui::chip::Tone;
use crate::ui::tokens::{R_CONTROL, SP2, SP3, SP4, SP5};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use crate::workshop::facts::summary;
use crate::workshop::{stage, Helper, Room, StageMsg, View, Who, Worker};
use dawsha_core::ids::SessionId;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, stack, Column};
use iced::{Element, Length, Padding};

const EMPTY: f32 = 336.0;
/// The card of who works on what, and the room for words in it.
const WIDE: f32 = 520.0;
const INNER: f32 = WIDE - SP4 * 2.0;
/// The lines of the screen a card shows, fewer while the person only stands near, and the helpers it lists.
const LINES: usize = 16;
const GLANCE: usize = 10;
const TEAM: usize = 5;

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

/// How a worker does, in words and in the colour its state has everywhere.
fn doing(worker: &Worker) -> (&'static str, Tone) {
    match worker.state {
        _ if worker.limited => ("Waits for its limit", Tone::Muted),
        State::Needs => ("Needs you", Tone::Needs),
        State::Working => ("Working", Tone::Working),
        State::Done => ("Finished", Tone::Done),
        State::Idle | State::Exited => ("Resting", Tone::Muted),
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

/// The name, how it does, and the way to close a card that was opened.
fn title<'a>(
    look: &Look,
    name: &str,
    (words, tone): (&'static str, Tone),
    open: bool,
) -> Element<'a, Msg> {
    let name = ui::fit_width(name, WIDE - 190.0, Role::DialogTitle, None);
    let mut line = row![
        container(ui::line(look, Role::DialogTitle, Ink::Text, name)).width(Length::Fill),
        ui::chip(look, tone, words)
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if open {
        let close = send(WorkshopMsg::Stage(StageMsg::Pick(None)));
        line = line.push(ui::icon_btn(
            look,
            icons::CLOSE,
            "Close",
            IconSize::Sm,
            false,
            Some(close),
        ));
    }
    line.into()
}

/// The session's own terminal, as it is now and in its colours, or None where there is nothing to read.
fn screen<'a>(app: &App, look: &Look, worker: &Worker, most: usize) -> Option<Element<'a, Msg>> {
    let (kind, rows) = screen_of(app, worker.id, most);
    if rows.is_empty() {
        return None;
    }
    let (size, height, _) = Role::MonoSm.metrics();
    let drawn = rows.iter().map(|row| {
        let row = std::slice::from_ref(row);
        let line = sized_line(app, row, kind, look.p, (size, Wrapping::None));
        let line = container(line).width(Length::Fill).height(height);
        line.clip(true).into()
    });
    let rows = Column::with_children(drawn).width(Length::Fill);
    Some(ui::well_card(look, rows, R_CONTROL).padding(SP3).into())
}

/// The step it is at, with how far the whole list is.
fn step<'a>(app: &App, look: &Look, worker: &Worker) -> Option<Element<'a, Msg>> {
    let plan = app.todo_feed.get(&SessionId(worker.id))?;
    if plan.total == 0 {
        return None;
    }
    let count = format!("{} of {}", plan.done, plan.total);
    let now = match plan.current.as_str() {
        "" if plan.done == plan.total => "All steps done",
        "" => "Between two steps",
        now => now,
    };
    let now = ui::fit_width(now, INNER - 70.0, Role::Body, None);
    let words = row![
        container(ui::line(look, Role::Body, Ink::Text, now)).width(Length::Fill),
        ui::line(look, Role::Secondary, Ink::Text3, count)
    ]
    .align_y(Vertical::Center);
    let part = plan.done as f32 / plan.total as f32;
    Some(column![words, thin(look, part)].spacing(SP2).into())
}

/// Each helper with the thing it does now.
fn team<'a>(look: &Look, worker: &Worker) -> Option<Element<'a, Msg>> {
    let words = worker.team()?;
    let mut list = column![ui::line(look, Role::Secondary, Ink::Text3, words)].spacing(SP2);
    for helper in worker.helpers.iter().take(TEAM) {
        let name = ui::fit_width(&helper.name, INNER * 0.5, Role::Body, None);
        let now = helper.recent.last().map_or("Just started", String::as_str);
        let now = ui::fit_width(now, INNER * 0.44, Role::Secondary, None);
        list = list.push(
            row![
                container(ui::line(look, Role::Body, Ink::Text, name)).width(Length::Fill),
                ui::line(look, Role::Secondary, Ink::Text2, now)
            ]
            .spacing(SP2)
            .align_y(Vertical::Center),
        );
    }
    let more = worker.helpers.len().saturating_sub(TEAM);
    if more > 0 {
        list = list.push(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{more} more"),
        ));
    }
    Some(list.into())
}

fn open_session<'a>(look: &Look, session: u64) -> Element<'a, Msg> {
    ui::btn(look, Kind::Primary, "Open session")
        .size(ui::Size::Md)
        .on_press(send(WorkshopMsg::Open(session)))
        .into()
}

/// What a session works on. `open` when the person asked for it, and not only stands near.
fn peek<'a>(app: &App, look: &Look, worker: &Worker, open: bool) -> Element<'a, Msg> {
    let mut body = column![
        title(look, &worker.name, doing(worker), open),
        ui::line(look, Role::Secondary, Ink::Text2, agent(worker.kind))
    ]
    .spacing(SP3);
    if worker.state == State::Needs && !worker.limited {
        let words = "It waits for your answer. Open the session to read all of what it asks.";
        body = body.push(ui::tc(look, Role::Body, Ink::Needs, words).width(Length::Fill));
    }
    let lines = if open { LINES } else { GLANCE };
    for part in [
        step(app, look, worker),
        screen(app, look, worker, lines),
        team(look, worker),
    ] {
        body = body.push(part);
    }
    if open {
        body = body.push(open_session(look, worker.id));
    }
    ui::floating_card(look, body, WIDE)
}

/// What a helper works on: it has no terminal of its own, so the last things it did stand here.
fn helper_peek<'a>(look: &Look, worker: &Worker, helper: &Helper, open: bool) -> Element<'a, Msg> {
    let lead = ui::fit_width(&worker.name, INNER - 140.0, Role::Secondary, None);
    let line = format!("{} helper of {lead}", agent(helper.kind));
    let mut body = column![
        title(look, &helper.name, ("Working", Tone::Working), open),
        ui::line(look, Role::Secondary, Ink::Text2, line)
    ]
    .spacing(SP3);
    let lines = if open { LINES } else { GLANCE };
    let from = helper.recent.len().saturating_sub(lines);
    let last = helper.recent.len().saturating_sub(1);
    let did = helper.recent.iter().enumerate().skip(from);
    let did = did.map(|(at, did)| {
        let ink = if at == last { Ink::Text } else { Ink::Text3 };
        let did = ui::fit_width(did, INNER - SP3 * 2.0, Role::MonoSm, None);
        ui::line(look, Role::MonoSm, ink, did).into()
    });
    let did = if helper.recent.is_empty() {
        column![ui::line(look, Role::MonoSm, Ink::Text3, "Just started")]
    } else {
        Column::with_children(did)
    };
    body = body.push(ui::well_card(look, did, R_CONTROL).padding(SP3));
    if open {
        body = body.push(open_session(look, worker.id));
    }
    ui::floating_card(look, body, WIDE)
}

/// The card of whoever was chosen, else of whoever stands before the person.
fn shown<'a>(app: &App, look: &Look, rooms: &[Room]) -> Option<Element<'a, Msg>> {
    let find = |who: Who| {
        let mut workers = rooms.iter().flat_map(|room| &room.desks);
        let worker = workers.find(|worker| worker.id == who.session)?;
        let Some(key) = who.helper else {
            return Some((worker, None));
        };
        let helper = worker.helpers.iter().find(|helper| helper.key == key)?;
        Some((worker, Some(helper)))
    };
    let state = &app.workshop;
    let picked = state.picked.and_then(find).map(|found| (found, true));
    let near = state.near.filter(|_| state.walking).and_then(find);
    let ((worker, helper), open) = picked.or(near.map(|found| (found, false)))?;
    Some(match helper {
        Some(helper) => helper_peek(look, worker, helper, open),
        None => peek(app, look, worker, open),
    })
}

/// Whether the chosen one is still here.
fn is_in(rooms: &[Room], who: Who) -> bool {
    let mut workers = rooms.iter().flat_map(|room| &room.desks);
    workers.any(|worker| {
        let mut keys = worker.helpers.iter().map(|helper| helper.key);
        worker.id == who.session && who.helper.is_none_or(|key| keys.any(|one| one == key))
    })
}

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let (rooms, left) = building(app);
    let head = head(app, &look, &rooms, left);
    let empty = rooms.is_empty();
    let shown = shown(app, &look, &rooms);
    let picked = app.workshop.picked.filter(|who| is_in(&rooms, *who));
    let view = View {
        rooms,
        day: look.light,
        still: app.reduced_motion,
        picked,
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
        let note = container(ui::floating_card(&look, start, EMPTY));
        layers = layers.push(note.center_x(Length::Fill).padding(Padding::ZERO.top(SP5)));
    }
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
