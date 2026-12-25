//! What the person said, in a rounded block of its own.

use super::look::Look;
use super::tokens::{R_POP, SP2, SP3};
use iced::widget::container;
use iced::{Background, Border, Element, Padding};

/// `content` on the raised colour, no wider than `width`.
pub fn bubble<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    width: f32,
) -> Element<'a, M> {
    let fill = look.p.raised;
    container(content)
        .padding(Padding::from([SP2 + 2.0, SP3 + 2.0]))
        .max_width(width)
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
