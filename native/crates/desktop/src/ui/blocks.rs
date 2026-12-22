//! Small drawn blocks for charts and timelines: a solid swatch (legend dots, hourly bars) and a
//! tinted span (a session on the day timeline).

use super::look::{alpha, Look};
use super::tokens::*;
use super::typo::Role;
use iced::alignment::Vertical;
use iced::widget::{container, mouse_area, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// A draggable account grip with a keyboard-readable tooltip.
pub fn account_drag_handle<'a, M: Clone + 'a>(
    look: &Look,
    on_start: M,
    on_finish: M,
) -> Element<'a, M> {
    mouse_area(super::button::tip_on(
        look,
        super::typo::tc(look, super::typo::Role::Label, super::look::Ink::Text2, "⠿"),
        "Drag to reorder accounts",
    ))
    .on_press(on_start)
    .on_release(on_finish)
    .into()
}

/// Sends the pointer enter and release messages used by account card dragging.
pub fn account_drop_target<'a, M: Clone + 'a>(
    content: impl Into<Element<'a, M>>,
    on_enter: M,
    on_release: M,
) -> Element<'a, M> {
    mouse_area(content)
        .on_enter(on_enter)
        .on_release(on_release)
        .into()
}

/// The colour an account's colour name stands for.
pub fn account_tint(look: &Look, name: &str) -> Color {
    match name {
        "blue" => look.p.terminal.blue,
        "violet" => look.p.terminal.magenta,
        "green" => look.p.terminal.green,
        "amber" => look.p.terminal.yellow,
        "rose" => look.p.terminal.red,
        "teal" => look.p.terminal.cyan,
        _ => look.p.terminal.bright_black,
    }
}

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
