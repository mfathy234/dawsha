//! What the terminal card adds while the person reviews everybody in their office: whose project it is, how far its
//! tasks are, and the way to the next one.

use crate::app::workshop::WorkshopMsg;
use crate::app::{App, Msg};
use crate::ui::tokens::{SP2, SP3};
use crate::ui::{self, Ink, Kind, Look, Role};
use crate::workshop::{Room, StageMsg, Worker};
use iced::alignment::Vertical;
use iced::widget::{container, row, space};
use iced::{Element, Length, Padding};

/// How high the line under the heading and the row of buttons are.
pub const ABOUT: f32 = 28.0;
pub const FOOT: f32 = 56.0;
const METER: f32 = 96.0;
/// The most the name of a project takes.
const PROJECT: f32 = 150.0;

fn send(message: StageMsg) -> Msg {
    Msg::Workshop(WorkshopMsg::Stage(message))
}

/// Its project, its tasks and its helpers, and how to get the keys to it and back.
pub(super) fn about<'a>(
    app: &App,
    look: &Look,
    worker: &Worker,
    rooms: &[Room],
) -> Element<'a, Msg> {
    let words = |ink, words: String| ui::line(look, Role::Secondary, ink, words);
    let mine = |room: &&Room| room.desks.iter().any(|one| one.id == worker.id);
    let project = rooms
        .iter()
        .find(mine)
        .map_or("", |room| room.name.as_str());
    let project = ui::fit_width(project, PROJECT, Role::Secondary, None);
    let mut line = row![words(Ink::Text2, project)]
        .spacing(SP3)
        .align_y(Vertical::Center);
    let (done, total) = (worker.done.min(worker.total), worker.total);
    if total > 0 {
        let part = done as f32 / total as f32;
        line = line.push(ui::meter(look, part, look.p.accent, METER));
        let word = if total == 1 { "task" } else { "tasks" };
        line = line.push(words(Ink::Text2, format!("{done} of {total} {word}")));
    } else {
        line = line.push(words(Ink::Text2, "No tasks".into()));
    }
    line = line.push(
        worker
            .model
            .as_ref()
            .map(|model| words(Ink::Text3, model.clone())),
    );
    line = line.push(worker.team().map(|team| words(Ink::Text2, team)));
    let keys = if app.workshop.typing {
        "Shift+Esc  Stop typing"
    } else {
        "E  Type to it"
    };
    line = line
        .push(space::horizontal())
        .push(words(Ink::Text3, keys.into()));
    container(line)
        .height(ABOUT)
        .padding(Padding::from([0.0, SP3]).bottom(SP2))
        .align_y(Vertical::Center)
        .into()
}

/// The way back, whose turn it is, and the way on.
pub(super) fn foot<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let review = app.workshop.review.as_ref()?;
    let (at, count) = (review.turn?, review.order.len());
    let last = at + 1 == count;
    let btn = |kind, words, message| {
        ui::btn(look, kind, words)
            .size(ui::Size::Md)
            .on_press_maybe(message)
    };
    let next = if last {
        StageMsg::Leave
    } else {
        StageMsg::Turn(true)
    };
    let line = row![
        btn(
            Kind::Ghost,
            "Send everyone back",
            Some(send(StageMsg::Leave))
        ),
        space::horizontal(),
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{} of {count}", at + 1)
        ),
        btn(
            Kind::Default,
            "Back",
            (at > 0).then(|| send(StageMsg::Turn(false)))
        ),
        btn(
            Kind::Primary,
            if last { "Finish" } else { "Next" },
            Some(send(next))
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let foot = container(line.width(Length::Fill))
        .height(FOOT)
        .padding(Padding::from([0.0, SP3]))
        .align_y(Vertical::Center);
    Some(foot.into())
}
