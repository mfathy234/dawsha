//! The signed-in account on the top bar: a round initial, then the name and a chevron when there is room.

use super::look::{alpha, mix, Ink, Look};
use super::tokens::{H_MD, R_PILL};
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::widget::{container, row};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The side of the round initial.
pub const AVATAR: f32 = 22.0;
/// The gap between the initial, the name and the chevron.
pub const PILL_GAP: f32 = 6.0;
/// The room around the initial at the button's start.
pub const PILL_PAD: f32 = 3.0;
/// The side of the chevron.
pub const CHEVRON: f32 = 12.0;

/// A ringed pill with `initials` in `tint`; `name` adds the words and the chevron.
pub fn account_pill<'a, M: Clone + 'a>(
    look: &Look,
    initials: String,
    tint: Color,
    name: Option<String>,
    open: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let fill = mix(tint, look.p.surface, 20.0);
    let letters = line(&look, Role::Caption, Ink::Text, initials)
        .size(10)
        .font(super::fonts::ui_semi())
        .color(tint);
    let avatar = container(letters)
        .center_x(Length::Fixed(AVATAR))
        .center_y(Length::Fixed(AVATAR))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: alpha(tint, 45.0),
                width: 1.0,
                radius: R_PILL.into(),
            },
            ..container::Style::default()
        });
    let named = name.is_some();
    let mut content = row![avatar].spacing(PILL_GAP).align_y(Vertical::Center);
    if let Some(name) = name {
        content = content
            .push(line(&look, Role::Body, Ink::Text2, name))
            .push(super::icon_sized(
                super::icons::CHEVRON_DOWN,
                CHEVRON,
                look.p.text3,
            ));
    }
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .height(Length::Fixed(H_MD))
    .padding(Padding {
        top: 0.0,
        right: if named { 2.0 * PILL_PAD } else { PILL_PAD },
        bottom: 0.0,
        left: PILL_PAD,
    })
    .on_press(on_press)
    .style(move |_, status| {
        let lifted = open
            || matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
        iced::widget::button::Style {
            background: lifted.then_some(Background::Color(look.hover)),
            text_color: look.p.text,
            border: Border {
                color: look.line,
                width: 1.0,
                radius: R_PILL.into(),
            },
            ..iced::widget::button::Style::default()
        }
    })
    .into()
}
