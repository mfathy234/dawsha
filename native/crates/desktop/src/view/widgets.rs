//! Control and button styles still used by the Tools screen until it moves to the design system.

use crate::theme::{Palette, RADIUS_CONTROL};
use iced::widget::{button, container};
use iced::{Background, Border, Color};

pub(super) fn surface(color: Color, border: Option<Border>) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: border.unwrap_or_default(),
        ..container::Style::default()
    }
}

pub(super) fn control(p: Palette, status: button::Status, on: bool) -> button::Style {
    let bg = match (on, status) {
        (true, _) => p.pop,
        (false, button::Status::Hovered | button::Status::Pressed) => p.pop,
        (false, button::Status::Disabled) => p.surface,
        (false, _) => p.raised,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if status == button::Status::Disabled {
            p.text3
        } else {
            p.text
        },
        border: Border {
            color: if on { p.accent } else { p.line2 },
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        ..button::Style::default()
    }
}

pub(super) fn primary(p: Palette, _status: button::Status) -> button::Style {
    button::Style {
        background: Some(Background::Color(p.accent)),
        text_color: p.on_accent,
        border: Border {
            color: p.accent,
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        ..button::Style::default()
    }
}

pub(super) fn danger(p: Palette, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if hovered {
            p.err
        } else {
            Color { a: 0.9, ..p.err }
        })),
        text_color: p.bg,
        border: Border {
            color: p.err,
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        ..button::Style::default()
    }
}
