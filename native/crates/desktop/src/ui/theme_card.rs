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

const MINI_H: f32 = 84.0;
const R_MINI: f32 = 4.0;
/// The height of one line of a theme's name.
const NAME_LINE: f32 = 18.0;

/// A theme card: `theme` is the palette the card pictures, `look` the window's own. `lines` is
/// how many lines the longest name of the row takes, so the row's cards end level.
pub fn theme_card<'a, M: Clone + 'a>(
    look: &Look,
    theme: Palette,
    name: impl Into<String>,
    selected: bool,
    lines: usize,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let bar = |color: Color, width: f32| swatch::<M>(color, width, 6.0, 3.0);
    let muted = |amount: f32| mix(theme.text2, theme.surface, amount);
    let side = container(
        column![
            bar(muted(70.0), 24.0),
            bar(mix(theme.accent, theme.surface, 70.0), 30.0),
            bar(muted(55.0), 18.0)
        ]
        .spacing(7.0),
    )
    .width(Length::FillPortion(27))
    .height(Length::Fill)
    .padding(Padding::from([8.0, 6.0]))
    .clip(true)
    .style(move |_| fill(theme.surface, R_MINI));
    let pane = container(
        column![
            bar(mix(theme.text2, theme.raised, 56.0), 48.0),
            bar(mix(theme.text2, theme.raised, 30.0), 64.0),
            bar(mix(theme.text2, theme.raised, 66.0), 40.0),
            Space::new().height(Length::Fill),
            swatch::<M>(mix(theme.accent, theme.raised, 70.0), 44.0, 12.0, R_MINI),
        ]
        .spacing(7.0),
    )
    .width(Length::FillPortion(73))
    .height(Length::Fill)
    .padding(8.0)
    .clip(true)
    .style(move |_| fill(theme.raised, R_MINI));
    let mini = container(row![side, pane].spacing(6.0))
        .height(Length::Fixed(MINI_H))
        .width(Length::Fill)
        .padding(8.0)
        .style(move |_| fill(theme.bg, R_TILE));
    let body = column![
        mini,
        container(tc(&look, Role::Label, Ink::Text, name.into()).width(Length::Fill))
            .height(Length::Fixed(NAME_LINE * lines as f32))
            .padding(Padding::from([0.0, SP1]))
    ]
    .spacing(SP2);
    super::press::press(body)
        .width(Length::Fill)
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
