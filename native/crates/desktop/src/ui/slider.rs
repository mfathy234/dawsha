//! The slider: a track for a whole number, with its value and unit at the right, as
//! Dawsha 1's range inputs in the theme picker. Dragging reports each step; letting go reports once.

use super::look::{Ink, Look};
use super::tokens::{R_PILL, SP2, SP_H};
use super::typo::{tc, Role};
use iced::widget::slider::{Handle, HandleShape, Rail, Style};
use iced::widget::{container, row};
use iced::{Alignment, Background, Border, Color, Element, Length};
use std::ops::RangeInclusive;

const TRACK_WIDTH: f32 = 240.0;
/// Wide enough for the longest value, so tracks in rows above each other line up.
const VALUE_WIDTH: f32 = 40.0;
const HANDLE_RADIUS: f32 = 7.0;
const HANDLE_RING: f32 = 2.0;

/// A slider over `range` that shows `value` followed by `unit`. `on_change` is sent as the handle
/// moves; `on_release` is sent once, when the handle is let go.
pub fn slider<'a, M: Clone + 'a>(
    look: &Look,
    range: RangeInclusive<u8>,
    value: u8,
    unit: &str,
    on_change: impl Fn(u8) -> M + 'a,
    on_release: M,
) -> Element<'a, M> {
    let look = *look;
    let change = std::rc::Rc::new(on_change);
    let by_key = change.clone();
    let (low, high) = (*range.start(), *range.end());
    let release = on_release.clone();
    let track = iced::widget::slider(range, value, move |value| change(value))
        .on_release(on_release)
        .step(1u8)
        .width(Length::Fixed(TRACK_WIDTH))
        .style(move |_, _| track_style(&look));
    let track = super::focus::stop(track).radius(R_PILL).step(move |by| {
        let next = value.saturating_add_signed(by).clamp(low, high);
        vec![by_key(next), release.clone()]
    });
    row![
        track,
        container(tc(
            &look,
            Role::Secondary,
            Ink::Text2,
            format!("{value}{unit}")
        ))
        .align_right(Length::Fixed(VALUE_WIDTH)),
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
