//! One tried thing shown large, before and after, with the way to the others.

use super::tried::{copy_button, mockup_button, remove_button, send};
use crate::app::turns::{MarkupMsg, TriedMsg, TurnMsg};
use crate::app::{App, Msg};
use crate::markup::Which;
use crate::tried::{Copied, Shot, Tried};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, image, row, Column, Row, Space};
use iced::{Alignment, ContentFit, Element, Length};

const WIDE: f32 = 1040.0;
/// The dialog without its picture and the strip.
const AROUND: f32 = 438.0;
/// What went wrong and what the agent did; the same height for every picture, so the buttons stay where they are.
const DETAILS_TALL: f32 = 128.0;
const PICTURE_LEAST: f32 = 120.0;
const PICTURE_MOST: f32 = 420.0;
const SMALL: (f32, f32) = (64.0, 40.0);
const STRIP_TALL: f32 = 56.0;
/// The title, the note field and one row of buttons with the space between them; these never scroll.
const PINNED: f32 = 152.0;
const ROW_TALL: f32 = 40.0;
/// From this width every button fits in one row.
const ONE_ROW: f32 = 760.0;

/// The open picture.
pub(in crate::view) fn dialog<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let (session, tried) = app.turns.tries.opened()?;
    let (at, count) = app.turns.tries.place()?;
    let width = WIDE.min(app.window.width - 2.0 * ui::tokens::SP4);
    let room = app.window.height - AROUND;
    // The strip goes first when there is no height for it.
    let strip_shown = count > 1 && room - STRIP_TALL >= PICTURE_LEAST;
    let strip_tall = if strip_shown { STRIP_TALL } else { 0.0 };
    let tall = (room - strip_tall).clamp(PICTURE_LEAST, PICTURE_MOST);
    let mut body =
        column![pictures(app, look, session, (at, count), tall)].spacing(ui::tokens::SP4);
    if strip_shown {
        body = body.push(strip(look, session, app.turns.tries.of(session), at));
    }
    let one_row = width >= ONE_ROW;
    let pinned = if one_row { PINNED } else { PINNED + ROW_TALL };
    let most = app.window.height - 2.0 * (ui::tokens::SP4 + ui::tokens::SP6) - pinned;
    let body = body.push(details(look, tried));
    // Only the middle scrolls, so the buttons are always in sight.
    let whole = column![
        head(look, tried, at, count),
        ui::scroll_fit(look, body, most.max(PICTURE_LEAST)),
        field(look, tried),
        actions(look, session, tried, one_row),
    ]
    .spacing(ui::tokens::SP4);
    Some(ui::dialog_layer_closing(
        look,
        ui::dialog_card(look, width, whole),
        send(TriedMsg::Open(None)),
    ))
}

fn head<'a>(look: &Look, tried: &Tried, at: usize, count: usize) -> Element<'a, Msg> {
    let title = ui::fit_text(&tried.title, 80);
    let mut head = row![ui::tc(look, Role::DialogTitle, Ink::Text, title).width(Length::Fill)]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center);
    head = head.push(super::tried::kind_chip(look, tried));
    if count > 1 {
        let words = format!("{} of {count}", at + 1);
        head = head.push(ui::line(look, Role::Secondary, Ink::Text3, words));
    }
    let close = Some(send(TriedMsg::Open(None)));
    head.push(ui::icon_btn(
        look,
        icons::CLOSE,
        "Close",
        IconSize::Sm,
        false,
        close,
    ))
    .into()
}

fn large<'a>(
    look: &Look,
    label: &'static str,
    shot: &Shot,
    tall: f32,
    (before, copy): (bool, Element<'a, Msg>),
) -> Element<'a, Msg> {
    let picture = image(shot.full.clone())
        .width(Length::Fill)
        .height(Length::Fixed(tall))
        .content_fit(ContentFit::ScaleDown);
    let full = || send(TriedMsg::Full(Some(before)));
    let picture = iced::widget::mouse_area(picture)
        .interaction(iced::mouse::Interaction::ZoomIn)
        .on_press(full());
    let fill = ui::icon_btn(
        look,
        icons::MAXIMIZE,
        "Full screen (F)",
        IconSize::Sm,
        false,
        Some(full()),
    );
    column![
        row![ui::line(look, Role::Label, Ink::Text, label), copy, fill]
            .spacing(ui::tokens::SP1)
            .align_y(Alignment::Center),
        ui::card::slab(look, picture).padding(ui::tokens::SP2),
    ]
    .spacing(ui::tokens::SP2)
    .width(Length::Fill)
    .into()
}

fn pictures<'a>(
    app: &App,
    look: &Look,
    session: SessionId,
    (at, count): (usize, usize),
    tall: f32,
) -> Element<'a, Msg> {
    let Some((_, tried)) = app.turns.tries.opened() else {
        return Space::new().into();
    };
    let copy = |before| {
        let title = tried.title.clone();
        let which = Copied {
            session,
            title,
            before,
        };
        copy_button(app, look, which)
    };
    let after = large(look, "After", &tried.after, tall, (false, copy(false)));
    let pair: Element<'a, Msg> = match &tried.before {
        Some(before) => row![
            large(look, "Before", before, tall, (true, copy(true))),
            after
        ]
        .spacing(ui::tokens::SP4)
        .into(),
        None => after,
    };
    if count < 2 {
        return pair;
    }
    let arrow = |icon, tip, by: isize, can: bool| {
        let step = can.then(|| send(TriedMsg::Step(by)));
        ui::icon_btn(look, icon, tip, IconSize::Md, false, step)
    };
    row![
        arrow(icons::CHEVRON_LEFT, "Previous", -1, at > 0),
        pair,
        arrow(icons::CHEVRON_RIGHT, "Next", 1, at + 1 < count),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

fn small<'a>(look: &Look, session: SessionId, tried: &Tried, open: bool) -> Element<'a, Msg> {
    let picture = image(tried.after.thumb.clone())
        .width(Length::Fixed(SMALL.0))
        .height(Length::Fixed(SMALL.1))
        .content_fit(ContentFit::Fill)
        .border_radius(ui::tokens::R_BADGE);
    let edge = open.then_some(look.p.accent);
    let marked = ui::fills::picked(picture, edge, ui::tokens::R_CONTROL);
    let jump = Some((session, tried.title.clone()));
    let press = ui::press::press(marked)
        .padding(0.0)
        .on_press(send(TriedMsg::Open(jump)))
        .lit(look);
    ui::tip_on(look, press, ui::fit_text(&tried.title, 40))
}

fn strip<'a>(look: &Look, session: SessionId, list: &[Tried], at: usize) -> Element<'a, Msg> {
    let pictures = list
        .iter()
        .enumerate()
        .map(|(index, tried)| small(look, session, tried, index == at));
    let strip = Row::with_children(pictures).spacing(ui::tokens::SP2);
    container(ui::sessions::sideways(look, strip))
        .height(Length::Fixed(STRIP_TALL))
        .into()
}

fn details<'a>(look: &Look, tried: &Tried) -> Element<'a, Msg> {
    let mut details = Column::new().spacing(ui::tokens::SP2);
    if let Some(note) = tried.note.as_ref().filter(|_| !tried.worked) {
        details = details.push(ui::tc(look, Role::Body, Ink::Danger, note.clone()));
    }
    if tried.right {
        let words = "You said it looks right";
        details = details.push(ui::line(look, Role::Secondary, Ink::Done, words));
    }
    // Shown once the agent has tried it again.
    if !tried.told && !tried.asked.is_empty() {
        details = details.push(ui::line(look, Role::Head, Ink::Text, "You asked for"));
        for comment in &tried.asked {
            let words = format!("{}. {}", comment.number, comment.text);
            details = details.push(ui::tc(look, Role::Body, Ink::Text2, words));
        }
    }
    if !tried.steps.is_empty() {
        let steps = tried.steps.iter().map(|step| {
            row![
                ui::icon_ink(look, icons::CHECK, ui::tokens::ICON_SM, Ink::Text3),
                ui::tc(look, Role::Body, Ink::Text2, step.clone()).width(Length::Fill),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center)
            .into()
        });
        let head = ui::line(look, Role::Head, Ink::Text, "What the agent did");
        details = details.push(head);
        details = details.push(Column::with_children(steps).spacing(ui::tokens::SP1));
    }
    container(ui::scroll_fit(look, details, DETAILS_TALL))
        .height(Length::Fixed(DETAILS_TALL))
        .width(Length::Fill)
        .into()
}

fn field<'a>(look: &Look, tried: &Tried) -> Element<'a, Msg> {
    ui::field(look, "Something wrong? Write it here", tried.draft.clone())
        .on_input(|text| send(TriedMsg::Note(text)))
        .on_submit(send(TriedMsg::Back))
        .into()
}

fn actions<'a>(look: &Look, session: SessionId, tried: &Tried, one_row: bool) -> Element<'a, Msg> {
    let written = !tried.draft.trim().is_empty();
    let right = ui::btn(look, Kind::Primary, "Looks right").on_press(send(TriedMsg::Right));
    let back = ui::btn(look, Kind::Default, "Send back with the note")
        .on_press_maybe(written.then(|| send(TriedMsg::Back)));
    let draw = MarkupMsg::Open(session, tried.title.clone(), Which::Built);
    let draw = ui::btn(look, Kind::Ghost, "Draw on it").on_press(Msg::Turn(TurnMsg::Markup(draw)));
    let first = row![right, back].spacing(ui::tokens::SP2);
    let more = row![
        draw,
        mockup_button(look, session, tried),
        remove_button(look, session, tried)
    ]
    .spacing(ui::tokens::SP2);
    // A filling space inside a wrapping row would always break the line.
    if one_row {
        return row![first, Space::new().width(Length::Fill), more].into();
    }
    column![first, more.wrap()].spacing(ui::tokens::SP2).into()
}
