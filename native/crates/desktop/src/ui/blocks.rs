//! Small drawn blocks for charts and timelines: a solid swatch (legend dots, hourly bars) and a
//! tinted span (a session on the day timeline).

use super::look::{alpha, Look};
use super::tokens::*;
use super::typo::Role;
use iced::alignment::Vertical;
use iced::widget::{container, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// A solid block of `color`, `width` x `height`, with corner `radius`.
pub fn swatch<'a, M: 'a>(color: Color, width: f32, height: f32, radius: f32) -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A span on a timeline: a soft fill of `tone` with a matching edge and a caption, taking
/// `portion` of its row. With a message it is pressable.
pub fn span<'a, M: Clone + 'a>(
    look: &Look,
    tone: Color,
    label: impl Into<String>,
    portion: u16,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let face = container(
        super::typo::plain(Role::Caption, label.into())
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .height(Length::Fill)
    .align_y(Vertical::Center)
    .clip(true);
    super::press::press(face)
        .width(Length::FillPortion(portion))
        .height(Length::Fixed(H_XS))
        .padding(Padding::from([0.0, SP2]))
        .on_press_maybe(on_press)
        .style(move |_, status| {
            let strength = match status {
                iced::widget::button::Status::Hovered => 28.0,
                iced::widget::button::Status::Pressed => 34.0,
                _ => 18.0,
            };
            iced::widget::button::Style {
                background: Some(Background::Color(alpha(tone, strength))),
                text_color: look.p.text,
                border: Border {
                    color: alpha(tone, 70.0),
                    width: 1.0,
                    radius: R_BADGE.into(),
                },
                ..iced::widget::button::Style::default()
            }
        })
        .into()
}
