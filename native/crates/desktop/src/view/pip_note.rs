//! What Pip is saying: a small card over Pip, or in the bottom corner where Pip has a card of its own.

use crate::app::{App, Msg};
use crate::pip_life::{Note, NoteSession, PipAct};
use crate::theme::Palette;
use crate::ui::{self, tokens::*, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Row};
use iced::{Element, Length, Padding};

pub(super) const WIDTH: f32 = 300.0;
/// A session's row, in lines of text.
const SESSION_ROW: f32 = 1.5;

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let note = app.pip_life.note.as_ref()?;
    let look = Look::new(p);
    let card = card(&look, note, WIDTH);
    let Some(spot) = crate::app::pip_card_spot(app, WIDTH) else {
        return Some(super::pip_over::over_pip(app, card, WIDTH));
    };
    // A card over the companion keeps its bottom edge there, whatever height it really takes.
    let pet = crate::app::pip_place(app, std::time::Instant::now());
    let placed = container(card).width(Length::Fill).height(Length::Fill);
    let placed = if spot.y > pet.1 {
        placed.padding(Padding {
            left: spot.x,
            top: spot.y,
            ..Padding::ZERO
        })
    } else {
        placed
            .padding(Padding {
                left: spot.x,
                bottom: app.window.height - spot.y - spot.height,
                ..Padding::ZERO
            })
            .align_bottom(Length::Fill)
    };
    Some(placed.into())
}

/// The note's card: its title, its lines and its answers. Home's Pip card shows the same one.
pub(super) fn card(look: &Look, note: &Note, width: f32) -> Element<'static, Msg> {
    // A session's row brings its own padding, so that its light reaches past the words; the rest gets the same.
    let inset = |part: iced::widget::Text<'static>| container(part).padding([0.0, SP1]);
    let mut body = column![].spacing(SP2);
    if let Some(title) = &note.title {
        body = body.push(inset(ui::t(look, Role::CardTitle, title.clone())));
    }
    if !note.sessions.is_empty() {
        let rows = note.sessions.iter().map(|each| session_row(look, each));
        body = body.push(column(rows));
    }
    for line in &note.lines {
        body = body.push(inset(ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            line.clone(),
        )));
    }
    if !note.actions.is_empty() {
        let buttons = note.actions.iter().enumerate().fold(
            Row::new().spacing(6),
            |list, (index, (label, act))| {
                let kind = if index == 0 && note.actions.len() > 1 {
                    Kind::Primary
                } else {
                    Kind::Default
                };
                list.push(
                    ui::btn(look, kind, ui::fit_text(label, 22))
                        .size(ui::Size::Sm)
                        .on_press(Msg::PipNote(act.clone())),
                )
            },
        );
        body = body.push(container(buttons.wrap()).padding([0.0, SP1]));
    }
    ui::menu(
        look,
        width,
        vec![container(body).padding(Padding::from([SP2, SP2])).into()],
    )
}

/// One session: its name in one line, and what there is to say about it at the end.
fn session_row(look: &Look, each: &NoteSession) -> Element<'static, Msg> {
    let face = row![
        container(ui::fit_line(look, Role::Body, Ink::Text, each.name.clone())).width(Length::Fill),
        ui::tc(look, Role::Secondary, Ink::Text3, each.about.clone()),
    ]
    .spacing(SP2)
    .align_y(iced::Alignment::Center);
    ui::press_row(look, face, false, Msg::PipNote(PipAct::Open(each.session)))
}

/// The room the note takes, counting two lines of text for each of its lines.
pub(super) fn room(app: &App) -> Option<iced::Rectangle> {
    if let Some(spot) = crate::app::pip_card_spot(app, WIDTH) {
        return Some(spot);
    }
    let note = app.pip_life.note.as_ref()?;
    let rows = note.lines.len() as f32 * 2.0 + if note.title.is_some() { 1.0 } else { 0.0 };
    let buttons = if note.actions.is_empty() { 0.0 } else { 40.0 };
    let height = (rows + SESSION_ROW * note.sessions.len() as f32) * 20.0 + buttons + 32.0;
    Some(super::pip_over::card_room(app, WIDTH, height))
}
