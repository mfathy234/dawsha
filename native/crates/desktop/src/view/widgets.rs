//! Small shared pieces: segmented buttons, agent marks, fonts and the control, row and button styles.

use crate::app::Msg;
use crate::pane::Kind;
use crate::settings::{Accent, Theme};
use crate::theme::{mark, palette, Palette, RADIUS_CONTROL};
use iced::widget::{button, container, text};
use iced::{Background, Border, Color, Element, Font, Length, Padding};

pub(super) fn segment<'a>(label: &'a str, on: bool, msg: Msg, p: Palette) -> Element<'a, Msg> {
    button(text(label).size(12))
        .padding(Padding::from([3.0, 10.0]))
        .style(move |_, status| control(p, status, on))
        .on_press(msg)
        .into()
}

#[allow(dead_code)] // Removed once the screens still being rebuilt in parallel are merged.
pub(super) fn mark_view<'a>(kind: Kind, theme: Theme) -> Element<'a, Msg> {
    let (letter, bg, fg) = mark(kind, theme);
    let line = palette(theme, Accent::Emerald).line2;
    container(
        text(letter)
            .size(11)
            .font(Font {
                weight: iced::font::Weight::Semibold,
                ..Font::MONOSPACE
            })
            .color(fg),
    )
    .width(Length::Fixed(20.0))
    .height(Length::Fixed(20.0))
    .center_x(Length::Fixed(20.0))
    .center_y(Length::Fixed(20.0))
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: if kind == Kind::Shell {
                line
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
            radius: (RADIUS_CONTROL - 2.0).into(),
        },
        ..container::Style::default()
    })
    .into()
}

pub(super) fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Semibold,
        ..Font::DEFAULT
    }
}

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

pub(super) fn row_style(p: Palette, status: button::Status, focused: bool) -> button::Style {
    let bg = match (focused, status) {
        (true, _) => Some(p.raised),
        (false, button::Status::Hovered | button::Status::Pressed) => Some(p.surface),
        _ => None,
    };
    button::Style {
        background: bg.map(Background::Color),
        text_color: p.text,
        border: Border {
            radius: RADIUS_CONTROL.into(),
            ..Border::default()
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
