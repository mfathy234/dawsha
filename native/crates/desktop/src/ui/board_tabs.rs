//! The Board's header tabs, and words side by side of which one is on.

use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::widget::{container, row};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The height of the Board's header.
pub const BOARD_HEAD: f32 = 54.0;

/// The fill and the line of the open one of a few words.
fn open_box(look: &Look, fill: Color) -> (Color, Color, Border) {
    let (fill, ink) = look.open_colors((fill, look.p.text));
    let edge = look.open_edge();
    let border = Border {
        color: edge,
        width: if edge.a > 0.0 {
            super::paper::line_width()
        } else {
            0.0
        },
        radius: R_CONTROL.into(),
    };
    (fill, ink, border)
}

/// The header's tabs, as tall as the header, the open one on a soft fill. A tab is its words, its count and its message.
pub fn board_tabs<'a, M: Clone + 'a>(
    look: &Look,
    tabs: Vec<(&'a str, Option<usize>, bool, M)>,
) -> Element<'a, M> {
    let look = *look;
    let mut strip = row![].spacing(SP1);
    for (label, count, selected, press) in tabs {
        let (fill, on, edge) = open_box(&look, look.tab_fill);
        let quiet = look.p.text3;
        let mut content = row![
            line(&look, Role::Action, Ink::Text, label).color(if selected { on } else { quiet })
        ]
        .spacing(6)
        .align_y(Vertical::Center);
        if let Some(count) = count {
            let words = line(&look, Role::Secondary, Ink::Text3, count.to_string());
            content = content.push(if selected && look.sharp() {
                words.color(on)
            } else {
                words
            });
        }
        let ground = if selected { fill } else { Color::TRANSPARENT };
        let edge = if selected { edge } else { Border::default() };
        let face = container(
            container(content)
                .height(Length::Fixed(H_LG))
                .align_y(Vertical::Center)
                .padding(Padding::from([0.0, SP3]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(ground)),
                    border: edge,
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
        let (fill, on, edge) = open_box(&look, look.hover);
        let ink = if selected { on } else { look.p.text3 };
        let face = container(
            line(
                &look,
                if look.sharp() {
                    Role::Action
                } else {
                    Role::Body
                },
                Ink::Text,
                label,
            )
            .color(ink),
        )
        .height(Length::Fill)
        .align_y(Vertical::Center);
        strip = strip.push(
            super::press::press(face)
                .height(Length::Fixed(height))
                .padding(Padding::from([0.0, SP3]))
                .on_press(press)
                .style(move |_, status| iced::widget::button::Style {
                    background: match (selected, status) {
                        (true, _) => Some(Background::Color(fill)),
                        (_, iced::widget::button::Status::Hovered) => {
                            Some(Background::Color(look.hover))
                        }
                        _ => None,
                    },
                    text_color: look.p.text,
                    border: if selected {
                        edge
                    } else {
                        Border {
                            radius: R_CONTROL.into(),
                            ..Border::default()
                        }
                    },
                    ..iced::widget::button::Style::default()
                }),
        );
    }
    strip.into()
}
