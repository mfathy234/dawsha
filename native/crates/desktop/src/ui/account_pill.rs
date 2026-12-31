//! An account's round initial: pressable on the top bar, and as a mark wherever a session or a list names the account.

use super::look::{mix, Ink, Look};
use super::tokens::R_PILL;
use super::typo::{line, Role};
use iced::widget::{button, container};
use iced::{Background, Border, Color, Element, Length};

/// The side of the round initial.
pub const AVATAR: f32 = 26.0;

/// The same disc as a mark, `side` across.
pub fn account_disc<'a, M: 'a>(
    look: &Look,
    initials: String,
    tint: Color,
    side: f32,
) -> Element<'a, M> {
    let fill = mix(tint, look.p.surface, 24.0);
    let share = if initials.chars().count() > 1 {
        0.46
    } else {
        0.6
    };
    let letters = super::typo::plain(Role::Caption, initials)
        .font(super::fonts::ui_semi())
        .size((side * share).min(11.0))
        .color(tint);
    container(letters)
        .center(Length::Fixed(side))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A disc with `initials` in `tint`.
pub fn account_pill<'a, M: Clone + 'a>(
    look: &Look,
    initials: String,
    tint: Color,
    open: bool,
    on_press: M,
) -> Element<'a, M> {
    let rest = mix(tint, look.p.surface, 20.0);
    let lifted = mix(tint, look.p.surface, 38.0);
    let pressed = mix(tint, look.p.surface, 46.0);
    let letters = line(look, Role::Caption, Ink::Text, initials)
        .font(super::fonts::ui_semi())
        .color(tint);
    super::press::press(container(letters).center(Length::Fill))
        .width(Length::Fixed(AVATAR))
        .height(Length::Fixed(AVATAR))
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| {
            let fill = match status {
                button::Status::Pressed => pressed,
                button::Status::Hovered => lifted,
                _ if open => lifted,
                _ => rest,
            };
            button::Style {
                background: Some(Background::Color(fill)),
                text_color: tint,
                border: Border {
                    radius: R_PILL.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .into()
}
