//! Bare faces for presses and plates: words that only change ink, and fills without an edge.

use super::look::Look;
use super::press::Press;
use iced::widget::{button, container};
use iced::{Background, Border, Color, Element};

impl<'a, M: 'a> Press<'a, M> {
    /// No face of its own: `rest` ink, and `over` under the pointer.
    pub fn words(self, rest: Color, over: Color) -> Self {
        self.style(move |_, status| button::Style {
            text_color: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                over
            } else {
                rest
            },
            ..button::Style::default()
        })
    }

    /// Filled with `rest`, and with `over` under the pointer.
    pub fn filled(self, rest: Option<Color>, over: Color, ink: Color, radius: f32) -> Self {
        self.style(move |_, status| button::Style {
            background: match status {
                button::Status::Hovered | button::Status::Pressed => Some(over),
                _ => rest,
            }
            .map(Background::Color),
            text_color: ink,
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
    }
}

/// `content` on a rounded plate of `fill`.
pub fn plate<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    fill: Color,
    radius: f32,
) -> iced::widget::Container<'a, M> {
    container(content).style(move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
}

/// The fill of a card under the pointer.
pub fn lifted(look: &Look) -> Color {
    if look.light {
        Color::from_rgb8(0xfa, 0xfb, 0xfa)
    } else {
        look.p.raised
    }
}
