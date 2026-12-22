//! A themed seek slider for replay controls.

use super::look::Look;
use iced::widget::slider::{Handle, HandleShape, Rail, Style};
use iced::widget::{slider, Slider};
use iced::{Background, Border, Color, Element};

/// A keyboard-accessible slider that also supports pointer dragging.
pub fn seek<'a, M: Clone + 'a>(
    look: &Look,
    position: f64,
    total: f64,
    on_change: impl Fn(f64) -> M + 'a,
) -> Slider<'a, f64, M> {
    let look = *look;
    slider(
        0.0..=total.max(1.0),
        position.clamp(0.0, total.max(1.0)),
        on_change,
    )
    .step(1.0)
    .style(move |_, _| Style {
        rail: Rail {
            backgrounds: (
                Background::Color(look.p.accent),
                Background::Color(look.line),
            ),
            width: 6.0,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 3.0.into(),
            },
        },
        handle: Handle {
            shape: HandleShape::Circle { radius: 8.0 },
            background: Background::Color(look.p.accent),
            border_color: look.p.surface,
            border_width: 2.0,
        },
    })
}

/// An element view of [`seek`].
pub fn seek_element<'a, M: Clone + 'a>(
    look: &Look,
    position: f64,
    total: f64,
    on_change: impl Fn(f64) -> M + 'a,
) -> Element<'a, M> {
    seek(look, position, total, on_change).into()
}
