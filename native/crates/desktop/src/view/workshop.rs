//! The Workshop page: its heading, the 3D building and the card of the chosen worker. The flat page is in
//! `workshop_flat`.

use super::workshop_peek::shown;
use crate::app::workshop::{building, has_keys, is_flat, WorkshopMsg};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP5};
use crate::ui::{self, icons, Choice, Ink, Kind, Look, Role};
use crate::workshop::facts::summary;
use crate::workshop::{stage, Decor, Light, Mode, Room, Scenery, StageMsg, View, Who};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, stack};
use iced::{Element, Length, Padding};

const EMPTY: f32 = 336.0;
/// How wide each of the three choices is.
const CHOICE: f32 = 200.0;

fn send(message: WorkshopMsg) -> Msg {
    Msg::Workshop(message)
}

/// The switch between the 3D view and the flat page.
fn switch<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let held = app.settings.workshop.view;
    let choices =
        Mode::ALL.map(|one| ui::segment(one.name(), one == held, send(WorkshopMsg::View(one))));
    let choices = ui::segmented(look, ui::SegStyle::Quiet, false, choices.into());
    row![ui::tc(look, Role::Secondary, Ink::Text2, "View"), choices]
        .spacing(SP2)
        .align_y(Vertical::Center)
        .into()
}

/// What stands on a page with nobody in.
pub(super) fn nobody<'a>(look: &Look) -> Element<'a, Msg> {
    let start = column![
        ui::line(look, Role::DialogTitle, Ink::Text, "Nobody is in yet"),
        ui::line(
            look,
            Role::Body,
            Ink::Text2,
            "Start an agent and it takes a desk here."
        ),
        ui::btn(look, Kind::Primary, "New session")
            .size(ui::Size::Md)
            .on_press(Msg::ToggleNew),
    ]
    .spacing(SP3)
    .width(Length::Fill)
    .align_x(Horizontal::Center);
    let note = container(ui::floating_card(look, start, EMPTY));
    note.center_x(Length::Fill)
        .padding(Padding::ZERO.top(SP5))
        .into()
}

pub(super) fn head<'a>(app: &App, look: &Look, rooms: &[Room], left: usize) -> Element<'a, Msg> {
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
        Kind::Default,
        if walking { "Leave" } else { "Walk inside" },
    )
    .size(ui::Size::Md)
    .on_press(send(WorkshopMsg::Walk(!walking)));
    let call = ui::btn(look, Kind::Primary, "Call everyone")
        .icon(icons::DESK_BELL)
        .size(ui::Size::Md)
        .on_press(send(WorkshopMsg::Stage(StageMsg::Call)));
    let back = ui::btn(look, Kind::Default, "Send everyone back")
        .size(ui::Size::Md)
        .on_press(send(WorkshopMsg::Stage(StageMsg::Leave)));
    let mut actions = row![].spacing(SP2).align_y(Vertical::Center);
    if !is_flat(app) {
        actions = actions.push(
            ui::btn(look, Kind::Ghost, "Reset view")
                .size(ui::Size::Md)
                .on_press(send(WorkshopMsg::Reset)),
        );
        if app.workshop.review.is_some() {
            actions = actions.push(back);
        } else if !rooms.is_empty() {
            actions = actions.push(walk).push(call);
        } else if !crate::app::workshop_plan::boards(app).0.is_empty() {
            // A run with no session open still has a room to walk into.
            actions = actions.push(walk);
        }
    }
    // A PC that cannot draw the 3D view has nothing to switch to.
    if !app.workshop.no_card {
        actions = actions.push(switch(app, look));
    }
    row![container(words).width(Length::Fill).clip(true), actions]
        .spacing(SP3)
        .align_y(Vertical::Center)
        .padding(Padding::from([SP2, SP2]))
        .into()
}

fn listed(all: &[(&str, &str)]) -> Vec<Choice> {
    all.iter()
        .map(|(id, name)| Choice::new(*id, *name))
        .collect()
}

/// The three choices as drop-downs: the look, the scenery and the light.
pub(super) fn pickers<'a>(app: &App, look: &Look) -> [(&'static str, Element<'a, Msg>); 3] {
    let held = app.settings.workshop;
    let decors = Decor::ALL.map(|one| (one.id(), one.name()));
    let sceneries = Scenery::ALL.map(|one| (one.id(), one.name()));
    let lights = Light::ALL.map(|one| (one.id(), one.name()));
    let decor = ui::select_field(look, listed(&decors), held.decor.id(), CHOICE, |id| {
        send(WorkshopMsg::Decor(Decor::from_id(Some(id.as_str()))))
    });
    let scenery = ui::select_field(look, listed(&sceneries), held.scenery.id(), CHOICE, |id| {
        send(WorkshopMsg::Scenery(Scenery::from_id(Some(id.as_str()))))
    });
    let light = ui::select_field(look, listed(&lights), held.light.id(), CHOICE, |id| {
        send(WorkshopMsg::Light(Light::from_id(Some(id.as_str()))))
    });
    [("Look", decor), ("Scenery", scenery), ("Light", light)]
}

/// The choices in a row under the heading, each under its name; they wrap in a narrow window.
fn choice_row<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let fields = pickers(app, look).into_iter().map(|(name, field)| {
        column![ui::tc(look, Role::Secondary, Ink::Text2, name), field]
            .spacing(SP1)
            .into()
    });
    let fields = iced::widget::Row::with_children(fields).spacing(SP3).wrap();
    container(fields).padding(Padding::from([0.0, SP2])).into()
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
    if is_flat(app) {
        return super::workshop_flat::page(app, p);
    }
    let look = Look::new(p);
    let (rooms, left) = building(app);
    let head = head(app, &look, &rooms, left);
    let choices = choice_row(app, &look);
    let shown = shown(app, &look, &rooms);
    let picked = app.workshop.picked.filter(|who| is_in(&rooms, *who));
    let (plans, more) = crate::app::workshop_plan::boards(app);
    let panel = super::workshop_plan::panel(app, &look, &plans, more);
    let empty = rooms.is_empty() && plans.is_empty();
    let stands = app.workshop.stands;
    let view = View {
        slate: crate::app::workshop_slate::slate(app, &rooms),
        rooms,
        day: app.settings.workshop.light.is_day(look.light),
        decor: app.settings.workshop.decor,
        scenery: app.settings.workshop.scenery,
        still: app.reduced_motion,
        picked,
        walking: app.workshop.walking && !empty,
        card: match picked {
            Some(_) if app.workshop_pane().is_some() => app.workshop_card().0 + SP4 * 2.0,
            Some(_) => super::workshop_peek::GLANCE + SP4 * 2.0,
            None => 0.0,
        },
        keys: has_keys(app),
        review: app.workshop.review.clone(),
        resets: app.workshop.resets,
        plans,
        stand: app.workshop.stand.map(|(run, close)| (stands, run, close)),
    };
    let mut layers = stack![].width(Length::Fill).height(Length::Fill);
    layers = layers.push(stage(view, |said| send(WorkshopMsg::Stage(said))));
    if empty {
        layers = layers.push(nobody(&look));
    }
    if let Some(shown) = shown {
        layers = layers.push(
            container(shown)
                .width(Length::Fill)
                .align_x(Horizontal::Right)
                .padding(SP4),
        );
    }
    let picture = row![layers].push(panel).spacing(SP2);
    column![head, choices, picture]
        .padding(SP2)
        .spacing(SP2)
        .into()
}
