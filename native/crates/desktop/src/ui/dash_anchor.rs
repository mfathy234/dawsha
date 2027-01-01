//! The parts of Home's hero: its search field, the card of what needs the user, its buttons, the companion's bubble
//! and the small chips beside it.

use super::card::card_style;
use super::look::{alpha, mix, Look};
use super::tokens::*;
use super::typo::{plain, Role};
use iced::alignment::Vertical;
use iced::border::Radius;
use iced::widget::{button, container, row};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The search field: a button that opens the command palette.
pub fn hero_search<'a, M: Clone + 'a>(
    look: &Look,
    words: &'static str,
    keys: &'static str,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let content = row![
        container(plain(Role::Body, words))
            .width(Length::Fill)
            .clip(true),
        plain(Role::Caption, crate::shortcuts::shown(keys))
    ]
    .spacing(SP4)
    .align_y(Vertical::Center);
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(40.0))
    .padding(Padding {
        left: SP4,
        right: SP4,
        ..Padding::ZERO
    })
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                look.press
            } else {
                look.fill_neutral
            })),
            text_color: if hovered { look.p.text } else { look.p.text2 },
            border: Border {
                radius: R_TILE.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// The card under the status line, as high as what it says and at least `height`.
pub fn hero_card<'a, M: 'a>(
    look: &Look,
    height: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let inside = row![
        container(content).width(Length::Fill),
        iced::widget::Space::new().height(Length::Fixed(height - 2.0 * SP4))
    ]
    .align_y(Vertical::Center);
    container(inside)
        .width(Length::Fill)
        .padding(Padding::from([SP4, SP6]))
        .style(move |_| card_style(&look))
        .into()
}

/// The one strong action of the hero, in the text colour turned round.
pub fn hero_button<'a, M: Clone + 'a>(
    look: &Look,
    words: &'static str,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let face = container(plain(Role::Label, words))
        .height(Length::Fill)
        .align_y(Vertical::Center);
    super::press::press(face)
        .height(Length::Fixed(H_LG))
        .padding(Padding::from([0.0, SP4]))
        .on_press(on_press)
        .style(move |_, status| {
            let fill = match status {
                button::Status::Hovered => mix(look.p.bg, look.p.text, 10.0),
                button::Status::Pressed => mix(look.p.bg, look.p.text, 18.0),
                _ => look.p.text,
            };
            button::Style {
                background: Some(Background::Color(fill)),
                text_color: look.p.bg,
                border: Border {
                    radius: R_CONTROL.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .into()
}

/// What the companion says; with a message it opens the session it speaks of.
pub fn hero_bubble<'a, M: Clone + 'a>(
    look: &Look,
    words: String,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let text = super::typo::plain(Role::Label, words).wrapping(iced::widget::text::Wrapping::Word);
    super::press::press(text)
        .padding(Padding::from([SP2, SP4]))
        .on_press_maybe(on_press)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered => mix(look.p.text, look.p.pop, 6.0),
                button::Status::Pressed => mix(look.p.text, look.p.pop, 12.0),
                _ => look.p.pop,
            })),
            text_color: look.p.text,
            border: if look.sharp() {
                look.outlined(SP4)
            } else {
                Border {
                    color: look.line,
                    width: 1.0,
                    radius: Radius {
                        top_left: SP4,
                        top_right: SP4,
                        bottom_left: SP4,
                        bottom_right: R_MICRO,
                    },
                }
            },
            ..button::Style::default()
        })
        .into()
}

/// A small quiet chip beside the companion; with a message it is a button.
pub fn hero_chip<'a, M: Clone + 'a>(
    look: &Look,
    words: String,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let face = container(plain(Role::Caption, words))
        .height(Length::Fill)
        .align_y(Vertical::Center);
    super::press::press(face)
        .height(Length::Fixed(H_SM))
        .padding(Padding::from([0.0, SP2]))
        .on_press_maybe(on_press)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered => look.press,
                button::Status::Pressed => alpha(look.p.text, 16.0),
                _ => look.fill_neutral,
            })),
            text_color: look.p.text2,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: R_PILL.into(),
            },
            ..button::Style::default()
        })
        .into()
}
