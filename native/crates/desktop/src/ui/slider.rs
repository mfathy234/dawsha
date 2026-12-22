//! The slider: a labelled track for a whole number, with its value and unit at the right, as
//! Electron's range inputs in the theme picker. Dragging reports each step; letting go reports once.

use super::look::{Ink, Look};
use super::tokens::{R_PILL, SP2, SP_H};
use super::typo::{tc, Role};
use iced::widget::row;
use iced::widget::slider::{Handle, HandleShape, Rail, Style};
use iced::{Alignment, Background, Border, Color, Element, Length};
use std::ops::RangeInclusive;

const HANDLE_RADIUS: f32 = 7.0;
const HANDLE_RING: f32 = 2.0;

/// A slider over `range` that shows `value` followed by `unit`. `on_change` is sent as the handle
/// moves; `on_release` is sent once, when the handle is let go.
pub fn slider<'a, M: Clone + 'a>(
    look: &Look,
    label: impl Into<String>,
    range: RangeInclusive<u8>,
    value: u8,
    unit: &str,
    on_change: impl Fn(u8) -> M + 'a,
    on_release: M,
) -> Element<'a, M> {
    let look = *look;
    let track = iced::widget::slider(range, value, on_change)
        .on_release(on_release)
        .step(1u8)
        .width(Length::Fill)
        .style(move |_, _| track_style(&look));
    row![
        tc(&look, Role::Label, Ink::Text, label.into()),
        track,
        tc(&look, Role::Secondary, Ink::Text2, format!("{value}{unit}")),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center)
    .into()
}

fn track_style(look: &Look) -> Style {
    let accent = look.p.accent;
    Style {
        rail: Rail {
            backgrounds: (
                Background::Color(accent),
                Background::Color(look.fill_neutral),
            ),
            width: SP_H,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: R_PILL.into(),
            },
        },
        handle: Handle {
            shape: HandleShape::Circle {
                radius: HANDLE_RADIUS,
            },
            background: Background::Color(accent),
            border_width: HANDLE_RING,
            border_color: look.p.surface,
        },
    }
}
