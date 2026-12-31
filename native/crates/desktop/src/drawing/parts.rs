//! The pieces of the drawing dialog that need their own styling: tool buttons, colour and width
//! choices, and the sheet's well.

use super::editor::{Editor, EditorMsg, Tool};
use super::icons;
use super::model::{Ink, Weight, WORDS_SIZE};
use super::svg::Colors;
use crate::ui::button::{icon_style, tip_on};
use crate::ui::icons::Icon;
use crate::ui::{icon_sized, press::press, Look};
use iced::widget::{canvas, container, stack};
use iced::{Background, Color, Element, Length, Padding};

const SIDE: f32 = 30.0;

/// A square choice that stays filled while it is the one in use.
fn choice<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    (size, color): (f32, Color),
    tip: &'a str,
    on: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let face = container(icon_sized(icon, size, color))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = press(face)
        .key(tip)
        .width(Length::Fixed(SIDE))
        .height(Length::Fixed(SIDE))
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |_, status| {
            let mut style = icon_style(&look, false, status);
            style.border.radius = crate::ui::tokens::R_CONTROL.into();
            if on {
                style.background = Some(Background::Color(look.tab_fill));
            }
            style
        });
    tip_on(&look, button, crate::shortcuts::shown(tip))
}

pub fn tools<'a, M: Clone + 'a>(
    look: &Look,
    current: Tool,
    send: impl Fn(EditorMsg) -> M,
) -> Vec<Element<'a, M>> {
    let all = [
        Tool::Select,
        Tool::Pen,
        Tool::Line,
        Tool::Arrow,
        Tool::Box,
        Tool::Words,
        Tool::Eraser,
    ];
    tools_of(look, &all, Some(current), send)
}

/// The buttons of the tools in `shown`.
pub fn tools_of<'a, M: Clone + 'a>(
    look: &Look,
    shown: &[Tool],
    current: Option<Tool>,
    send: impl Fn(EditorMsg) -> M,
) -> Vec<Element<'a, M>> {
    [
        (Tool::Select, icons::CURSOR, "Select and move"),
        (Tool::Pen, icons::PEN, "Pen"),
        (Tool::Line, icons::LINE, "Line"),
        (Tool::Arrow, icons::ARROW, "Arrow"),
        (Tool::Box, icons::BOX, "Box"),
        (Tool::Words, icons::WORDS, "Words"),
        (
            Tool::Eraser,
            crate::ui::icons::ERASER,
            "Eraser: takes a whole line",
        ),
    ]
    .into_iter()
    .filter(|(tool, ..)| shown.contains(tool))
    .map(|(tool, icon, tip)| {
        let message = send(EditorMsg::Tool(tool));
        let ink = (16.0, look.p.text);
        choice(look, icon, ink, tip, current == Some(tool), Some(message))
    })
    .collect()
}

/// The tool that drops a numbered comment.
pub fn comment<'a, M: Clone + 'a>(look: &Look, on: bool, message: M) -> Element<'a, M> {
    let ink = (16.0, look.p.text);
    let icon = crate::ui::icons::SPEECH;
    choice(look, icon, ink, "Comment", on, Some(message))
}

pub fn inks<'a, M: Clone + 'a>(
    look: &Look,
    current: Ink,
    send: impl Fn(EditorMsg) -> M,
) -> Vec<Element<'a, M>> {
    inks_of(look, &Ink::ALL, current, send)
}

/// The colour buttons, in the order of `shown`.
pub fn inks_of<'a, M: Clone + 'a>(
    look: &Look,
    shown: &[Ink],
    current: Ink,
    send: impl Fn(EditorMsg) -> M,
) -> Vec<Element<'a, M>> {
    let colors = Colors::of(&look.p);
    shown
        .iter()
        .copied()
        .map(|ink| {
            let tip = match ink {
                Ink::Ink => "Ink",
                Ink::Red => "Red",
                Ink::Blue => "Blue",
                Ink::Amber => "Amber",
            };
            let message = send(EditorMsg::Ink(ink));
            let dot = (14.0, colors.get(ink));
            choice(look, icons::DOT, dot, tip, ink == current, Some(message))
        })
        .collect()
}

pub fn weights<'a, M: Clone + 'a>(
    look: &Look,
    current: Weight,
    send: impl Fn(EditorMsg) -> M,
) -> Vec<Element<'a, M>> {
    [(Weight::Thin, 4.0, "Thin"), (Weight::Thick, 10.0, "Thick")]
        .into_iter()
        .map(|(weight, size, tip)| {
            let message = send(EditorMsg::Weight(weight));
            let dot = (size, look.p.text);
            choice(look, icons::DOT, dot, tip, weight == current, Some(message))
        })
        .collect()
}

/// Undo or redo: dimmed while there is nothing to step to.
pub fn step<'a, M: Clone + 'a>(look: &Look, redo: bool, message: Option<M>) -> Element<'a, M> {
    let ink = match message {
        Some(_) => look.p.text,
        None => look.p.text3.scale_alpha(0.35),
    };
    let (icon, tip) = match redo {
        true => (icons::REDO, "Redo, Ctrl+Y"),
        false => (icons::UNDO, "Undo, Ctrl+Z"),
    };
    choice(look, icon, (16.0, ink), tip, false, message)
}

/// The sheet in its well, with the box for words standing where they will go.
pub fn stage<'a, M: Clone + 'a>(
    look: &Look,
    editor: &'a Editor,
    typed: Option<Element<'a, M>>,
    send: impl Fn(EditorMsg) -> M + 'a,
) -> Element<'a, M> {
    let ground = look.p.well;
    let sheet = canvas(super::canvas::Sheet {
        editor,
        colors: Colors::of(&look.p),
        marked: look.p.raised,
        send: Box::new(send),
    })
    .width(Length::Fill)
    .height(Length::Fill);
    let mut layers = stack![sheet].width(Length::Fill).height(Length::Fill);
    if let (Some(typing), Some(field)) = (&editor.typing, typed) {
        let line = WORDS_SIZE * typing.scale;
        let place = Padding::ZERO
            .left(typing.screen.x)
            .top((typing.screen.y - line).max(0.0));
        layers = layers.push(container(field).padding(place));
    }
    container(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(ground)),
            border: iced::border::rounded(crate::ui::tokens::R_TILE),
            ..container::Style::default()
        })
        .into()
}
