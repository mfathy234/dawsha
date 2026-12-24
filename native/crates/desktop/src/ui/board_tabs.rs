//! The Board's header tabs, and words side by side of which one is on.

use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::widget::{container, row};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The height of the Board's header.
pub const BOARD_HEAD: f32 = 54.0;

/// The header's tabs, as tall as the header, the open one on a soft fill. A tab is its words, its count and its message.
pub fn board_tabs<'a, M: Clone + 'a>(
    look: &Look,
    tabs: Vec<(&'a str, Option<usize>, bool, M)>,
) -> Element<'a, M> {
    let look = *look;
    let mut strip = row![].spacing(SP1);
    for (label, count, selected, press) in tabs {
        let ink = if selected { Ink::Text } else { Ink::Text3 };
        let mut content = row![line(&look, Role::Label, ink, label)]
            .spacing(6)
            .align_y(Vertical::Center);
        if let Some(count) = count {
            content = content.push(line(&look, Role::Secondary, Ink::Text3, count.to_string()));
        }
        let ground = if selected {
            look.tab_fill
        } else {
            Color::TRANSPARENT
        };
        let face = container(
            container(content)
                .height(Length::Fixed(H_LG))
                .align_y(Vertical::Center)
                .padding(Padding::from([0.0, SP3]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(ground)),
                    border: Border {
                        radius: R_CONTROL.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
        )
        .height(Length::Fixed(BOARD_HEAD))
        .align_y(Vertical::Center);
        strip = strip.push(super::press::press(face).padding(0).on_press(press).style(
            move |_, _| iced::widget::button::Style {
                text_color: look.p.text,
                ..iced::widget::button::Style::default()
            },
        ));
    }
    strip.into()
}

/// Words side by side of which one is on: no track, the chosen one on the hover fill.
pub fn flat_choices<'a, M: Clone + 'a>(
    look: &Look,
    height: f32,
    options: Vec<(&'a str, bool, M)>,
) -> Element<'a, M> {
    let look = *look;
    let mut strip = row![].spacing(SP_H);
    for (label, selected, press) in options {
        let ink = if selected { Ink::Text } else { Ink::Text3 };
        let face = container(line(&look, Role::Body, ink, label))
            .height(Length::Fill)
            .align_y(Vertical::Center);
        strip = strip.push(
            super::press::press(face)
                .height(Length::Fixed(height))
                .padding(Padding::from([0.0, SP3]))
                .on_press(press)
                .style(move |_, status| iced::widget::button::Style {
                    background: (selected || status == iced::widget::button::Status::Hovered)
                        .then_some(Background::Color(look.hover)),
                    text_color: look.p.text,
                    border: Border {
                        radius: R_CONTROL.into(),
                        ..Border::default()
                    },
                    ..iced::widget::button::Style::default()
                }),
        );
    }
    strip.into()
}
