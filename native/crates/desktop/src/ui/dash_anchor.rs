//! The parts of the two dark cards: their ground, pills, search field, stat tiles, link and heart.

use super::card::card_style;
use super::dash::{dot, edge};
use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, plain, Role};
use iced::alignment::Vertical;
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{column, container, row, Space};
use iced::{Background, Border, Color, Degrees, Element, Gradient, Length, Padding};

/// The dark card with a glow from its top left corner and an edge all round, dark in every theme. Inside another
/// card it is not `framed`: it has no edge, corner or shadow of its own.
pub fn glow_card<'a, M: 'a>(
    look: &Look,
    framed: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let ground = look.anchor_to;
    let glow = mix(look.p.accent, Color::from_rgb8(0x0d, 0x12, 0x10), 17.0);
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| {
            let gradient = Linear::new(Degrees(135.0))
                .add_stop(0.0, glow)
                .add_stop(0.42, ground)
                .add_stop(1.0, ground);
            container::Style {
                background: Some(Background::Gradient(Gradient::Linear(gradient))),
                text_color: Some(look.anchor_ink),
                border: if framed {
                    edge(
                        if look.light {
                            look.line_strong
                        } else {
                            look.line
                        },
                        R_CARD,
                    )
                } else {
                    // Square under the card's head; round at the bottom, so it stays inside that card's corners.
                    Border {
                        radius: Radius {
                            bottom_left: R_CARD - 1.0,
                            bottom_right: R_CARD - 1.0,
                            ..Radius::default()
                        },
                        ..Border::default()
                    }
                },
                shadow: if framed {
                    card_style(&look).shadow
                } else {
                    Default::default()
                },
                ..container::Style::default()
            }
        })
        .into()
}

/// An outlined status pill on a dark card, with an optional dot.
pub fn glow_pill<'a, M: 'a>(
    look: &Look,
    words: impl Into<String>,
    dot_color: Option<Color>,
    needs: bool,
) -> Element<'a, M> {
    let look = *look;
    let ink = if needs {
        Color::from_rgb8(0xff, 0xc2, 0x7a)
    } else {
        look.anchor_ink
    };
    let mut content = row![].spacing(6).align_y(Vertical::Center);
    if let Some(color) = dot_color {
        content = content.push(dot(color, 7.0));
    }
    content = content.push(line(&look, Role::Caption, Ink::Anchor, words.into()).color(ink));
    container(content)
        .height(Length::Fixed(22.0))
        .padding(Padding::from([0.0, 10.0]))
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(if needs {
                Color::from_rgba8(255, 165, 79, 0.12)
            } else {
                alpha(Color::WHITE, 6.0)
            })),
            border: edge(alpha(Color::WHITE, 14.0), R_PILL),
            ..container::Style::default()
        })
        .into()
}

/// The search field on the Welcome card: a button that opens the command palette.
pub fn glow_search<'a, M: Clone + 'a>(
    look: &Look,
    words: &'static str,
    keys: &'static str,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let kbd = container(plain(Role::Caption, keys).color(look.anchor_ink))
        .height(Length::Fixed(H_XS))
        .padding(Padding::from([0.0, SP2]))
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(alpha(Color::WHITE, 10.0))),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let content = row![
        container(plain(Role::Body, words))
            .width(Length::Fill)
            .clip(true),
        kbd
    ]
    .spacing(SP4)
    .align_y(Vertical::Center);
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(34.0))
    .padding(Padding {
        left: 14.0,
        right: SP2,
        ..Padding::ZERO
    })
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(
            status,
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
        );
        iced::widget::button::Style {
            background: None,
            text_color: if hovered {
                look.anchor_ink
            } else {
                look.anchor_muted
            },
            border: edge(
                alpha(Color::WHITE, if hovered { 30.0 } else { 14.0 }),
                R_PILL,
            ),
            ..iced::widget::button::Style::default()
        }
    })
    .into()
}

/// A small tile on a dark card: a label over its bold value.
pub fn glow_stat<'a, M: 'a>(
    look: &Look,
    label: &'static str,
    value: impl Into<String>,
) -> Element<'a, M> {
    let look = *look;
    container(column![
        line(&look, Role::Secondary, Ink::AnchorMuted, label),
        line(&look, Role::SectionTitle, Ink::Anchor, value.into()),
    ])
    .padding(Padding::from([SP2, SP3]))
    .style(move |_| container::Style {
        background: Some(Background::Color(look.anchor_fill)),
        border: edge(look.anchor_line, R_TILE),
        ..container::Style::default()
    })
    .into()
}

/// Words that are a link on a dark card.
pub fn glow_link<'a, M: Clone + 'a>(
    look: &Look,
    words: &'static str,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let face = column![
        line(&look, Role::Secondary, Ink::AnchorMuted, words),
        container(Space::new().width(Length::Fill).height(Length::Fixed(1.0))).style(move |_| {
            container::Style {
                background: Some(Background::Color(look.anchor_muted)),
                ..container::Style::default()
            }
        })
    ]
    .width(Length::Shrink);
    super::press::press(face)
        .padding(0)
        .on_press(on_press)
        .style(move |_, _| iced::widget::button::Style {
            text_color: look.anchor_ink,
            ..iced::widget::button::Style::default()
        })
        .into()
}

/// The round outlined heart on Pip's card.
pub fn glow_heart<'a, M: Clone + 'a>(
    look: &Look,
    tip: &'static str,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let face = container(plain(Role::Body, "♥"))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = super::press::press(face)
        .width(Length::Fixed(30.0))
        .height(Length::Fixed(30.0))
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| iced::widget::button::Style {
            background: Some(Background::Color(alpha(
                Color::WHITE,
                match status {
                    iced::widget::button::Status::Hovered => 10.0,
                    iced::widget::button::Status::Pressed => 16.0,
                    _ => 0.0,
                },
            ))),
            text_color: look.anchor_ink,
            border: edge(alpha(Color::WHITE, 20.0), R_PILL),
            ..iced::widget::button::Style::default()
        });
    super::button::tip_on(&look, button, tip)
}
