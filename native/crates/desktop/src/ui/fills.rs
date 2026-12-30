//! Plain fills, edges and washes behind content, for screens that need no whole card.

use super::press::Press;
use super::tokens::{R_CARD, R_TAB};
use super::{fonts, Look};
use iced::gradient::Linear;
use iced::widget::button::{Status, Style};
use iced::widget::{container, text};
use iced::{Background, Border, Color, Degrees, Element, Gradient, Length};

fn round(radius: f32) -> Border {
    Border {
        radius: radius.into(),
        ..Border::default()
    }
}

/// `content` on `fill`, or on nothing, with rounded corners and no line.
pub fn on_fill<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    fill: Option<Color>,
    radius: f32,
) -> container::Container<'a, M> {
    container(content).style(move |_| container::Style {
        background: fill.map(Background::Color),
        border: round(radius),
        ..container::Style::default()
    })
}

/// `content` inside a line that shows only when `edge` is given; the room for it is always kept.
pub fn picked<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    edge: Option<Color>,
    radius: f32,
) -> container::Container<'a, M> {
    container(content)
        .padding(2)
        .style(move |_| container::Style {
            border: Border {
                color: edge.unwrap_or(Color::TRANSPARENT),
                width: 2.0,
                radius: radius.into(),
            },
            ..container::Style::default()
        })
}

/// A large card that starts in a soft `wash` and fades into the card's own fill.
pub fn washed<'a, M: 'a>(
    look: &Look,
    wash: Color,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let (fill, line) = (look.card_fill(), look.line);
    let sharp = look.sharp().then(|| look.card_edge(R_CARD));
    container(content).width(Length::Fill).style(move |_| {
        // Print and pixels have no soft colour behind words.
        if let Some(border) = sharp {
            return container::Style {
                background: Some(Background::Color(fill)),
                border,
                ..container::Style::default()
            };
        }
        let gradient = Linear::new(Degrees(120.0))
            .add_stop(0.0, wash)
            .add_stop(0.6, fill);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(gradient))),
            border: Border {
                color: line,
                width: 1.0,
                radius: (R_CARD + 2.0).into(),
            },
            ..container::Style::default()
        }
    })
}

/// A maker's letter in a rounded square.
pub fn letter<'a, M: 'a>(
    letter: &'a str,
    fill: Color,
    ink: Color,
    side: f32,
) -> container::Container<'a, M> {
    let words = text(letter).size(13).font(fonts::ui_semi()).color(ink);
    on_fill(words, Some(fill), side * 0.29).center(Length::Fixed(side))
}

/// The same colour, let through when it is not the chosen one.
pub fn dimmed(color: Color, on: bool) -> Color {
    Color {
        a: if on { 1.0 } else { 0.55 },
        ..color
    }
}

/// A table row that can be pressed; the open one stays filled.
pub fn table_row<'a, M: Clone + 'a>(look: &Look, press: Press<'a, M>, on: bool) -> Press<'a, M> {
    let (hover, fill) = (look.hover, look.fill_neutral);
    press.style(move |_, status| {
        let lit = matches!(status, Status::Hovered | Status::Pressed);
        let shown = if on { Some(fill) } else { lit.then_some(hover) };
        Style {
            background: shown.map(Background::Color),
            border: round(R_TAB),
            ..Style::default()
        }
    })
}
