//! A theme card for Settings: a small picture of the theme drawn in its own colours (a side
//! column and a pane with a few lines and an accent mark) above its name, as the Electron
//! theme grid shows it. The chosen card has an accent ring.

use super::blocks::swatch;
use super::look::{mix, Ink, Look};
use super::tokens::*;
use super::typo::{tc, Role};
use crate::theme::Palette;
use iced::widget::{column, container, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The card's width, as Electron's grid columns start at 150 px.
pub const THEME_CARD_W: f32 = 156.0;
const MINI_H: f32 = 84.0;
const R_MINI: f32 = 4.0;

/// A theme card: `theme` is the palette the card pictures, `look` the window's own.
pub fn theme_card<'a, M: Clone + 'a>(
    look: &Look,
    theme: Palette,
    name: impl Into<String>,
    selected: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let bar = |color: Color, width: f32| swatch::<M>(color, width, 6.0, 3.0);
    let side = container(
        column![
            bar(theme.text2, 22.0),
            bar(theme.text3, 30.0),
            bar(theme.text3, 18.0)
        ]
        .spacing(7.0),
    )
    .width(Length::FillPortion(27))
    .height(Length::Fill)
    .padding(Padding::from([8.0, 6.0]))
    .style(move |_| fill(theme.surface, R_MINI));
    let pane = container(
        column![
            bar(theme.text, 48.0),
            bar(theme.text2, 64.0),
            bar(theme.text3, 40.0),
            Space::new().height(Length::Fill),
            bar(theme.accent, 28.0),
        ]
        .spacing(7.0),
    )
    .width(Length::FillPortion(73))
    .height(Length::Fill)
    .padding(8.0)
    .style(move |_| fill(theme.raised, R_MINI));
    let mini = container(row![side, pane].spacing(6.0))
        .height(Length::Fixed(MINI_H))
        .width(Length::Fill)
        .padding(8.0)
        .style(move |_| fill(theme.bg, R_TILE));
    let body = column![
        mini,
        container(tc(&look, Role::Label, Ink::Text, name.into()).width(Length::Fill))
            .padding(Padding::from([0.0, SP1]))
    ]
    .spacing(SP2);
    super::press::press(body)
        .width(Length::Fixed(THEME_CARD_W))
        .padding(Padding {
            top: SP2,
            right: SP2,
            bottom: SP3,
            left: SP2,
        })
        .on_press(on_press)
        .style(move |_, status| iced::widget::button::Style {
            background: Some(Background::Color(match status {
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                    mix(look.p.text, look.p.raised, 6.0)
                }
                _ => look.p.raised,
            })),
            text_color: look.p.text,
            border: Border {
                color: if selected { look.p.accent } else { look.ring },
                width: if selected { 2.0 } else { 1.0 },
                radius: R_CARD.into(),
            },
            ..iced::widget::button::Style::default()
        })
        .into()
}

fn fill(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}
