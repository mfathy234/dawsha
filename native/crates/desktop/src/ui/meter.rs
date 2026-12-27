//! A thin plain bar for a measured part, and the rounded sheet a page of measurements sits on.

use super::look::{alpha, Look};
use super::tokens::R_POP;
use iced::gradient::Linear;
use iced::widget::{container, progress_bar};
use iced::{Background, Border, Color, Degrees, Element, Gradient, Length};

const GIRTH: f32 = 6.0;

/// `part` is 0 to 1.
pub fn meter<'a, M: 'a>(look: &Look, part: f32, color: Color, width: f32) -> Element<'a, M> {
    let track = look.fill_neutral;
    let fade = Linear::new(Degrees(90.0))
        .add_stop(0.0, alpha(color, 30.0))
        .add_stop(1.0, color);
    progress_bar(0.0..=1.0, part.clamp(0.0, 1.0))
        .length(Length::Fixed(width))
        .girth(Length::Fixed(GIRTH))
        .style(move |_| progress_bar::Style {
            background: Background::Color(track),
            bar: Background::Gradient(Gradient::Linear(fade)),
            border: Border {
                radius: (GIRTH / 2.0).into(),
                ..Border::default()
            },
        })
        .into()
}

/// `content` filling a rounded surface.
pub fn sheet<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let fill = look.p.surface;
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_POP.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}
