//! The signed-in account on the top bar: a round initial. Its name is in the tooltip and in the menu under it.

use super::look::{mix, Ink, Look};
use super::tokens::R_PILL;
use super::typo::{line, Role};
use iced::widget::{button, container};
use iced::{Background, Border, Color, Element, Length};

/// The side of the round initial.
pub const AVATAR: f32 = 26.0;

/// A disc with `initials` in `tint`.
pub fn account_pill<'a, M: Clone + 'a>(
    look: &Look,
    initials: String,
    tint: Color,
    open: bool,
    on_press: M,
) -> Element<'a, M> {
    let rest = mix(tint, look.p.surface, 20.0);
    let lifted = mix(tint, look.p.surface, 32.0);
    let letters = line(look, Role::Caption, Ink::Text, initials)
        .font(super::fonts::ui_semi())
        .color(tint);
    super::press::press(container(letters).center(Length::Fill))
        .width(Length::Fixed(AVATAR))
        .height(Length::Fixed(AVATAR))
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| {
            let up = open || matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if up { lifted } else { rest })),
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
