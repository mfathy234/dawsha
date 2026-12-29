//! The Workshop page: its heading, the 3D building and the card of the chosen worker.

use super::workshop_peek::shown;
use crate::app::workshop::{building, has_keys, WorkshopMsg};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::tokens::{SP2, SP3, SP4, SP5};
use crate::ui::{self, Ink, Kind, Look, Role};
use crate::workshop::facts::summary;
use crate::workshop::{stage, Room, View, Who};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, stack};
use iced::{Element, Length, Padding};

const EMPTY: f32 = 336.0;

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
        card: match picked {
            Some(_) if app.workshop_pane().is_some() => app.workshop_card().0 + SP4 * 2.0,
            Some(_) => super::workshop_peek::GLANCE + SP4 * 2.0,
            None => 0.0,
        },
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
