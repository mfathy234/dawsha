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

/// A round colour `side` wide; the chosen one stands in a ring with a gap round it.
pub fn ringed<'a, M: 'a>(
    look: &Look,
    dot: Element<'a, M>,
    side: f32,
    chosen: bool,
) -> Element<'a, M> {
    const GAP: f32 = 3.0;
    let ring = if chosen {
        look.p.text
    } else {
        Color::TRANSPARENT
    };
    container(dot)
        .padding(GAP)
        .style(move |_| container::Style {
            border: Border {
                color: ring,
                width: 2.0,
                radius: (side / 2.0 + GAP).into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A round colour to pick, `side` wide; the chosen one has an accent ring.
pub fn color_dot<'a, M: Clone + 'a>(
    look: &Look,
    color: Color,
    side: f32,
    chosen: bool,
    on_press: M,
) -> Element<'a, M> {
    let ring = if chosen {
        look.p.accent
    } else {
        Color::TRANSPARENT
    };
    super::press::press(Space::new())
        .padding(0)
        .ring(side / 2.0)
        .width(Length::Fixed(side))
        .height(Length::Fixed(side))
        .on_press(on_press)
        .style(move |_, _| iced::widget::button::Style {
            background: Some(Background::Color(color)),
            border: Border {
                color: ring,
                width: 2.0,
                radius: (side / 2.0).into(),
            },
            ..iced::widget::button::Style::default()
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

/// A row of code with a soft band of `color` behind it, or none.
pub fn tint_row<'a, M: 'a>(
    color: Option<Color>,
    content: impl Into<iced::Element<'a, M>>,
) -> iced::Element<'a, M> {
    container(content)
        .width(Length::Fill)
        .padding(iced::Padding::from([0.0, 12.0]))
        .clip(true)
        .style(move |_| container::Style {
            background: color.map(|color| Background::Color(super::look::alpha(color, 14.0))),
            ..container::Style::default()
        })
        .into()
}

/// The fill behind a borderless inset: a diff, a command's output or a check's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsetFill {
    /// The sunken well.
    Well,
    /// The pane surface.
    Surface,
}

/// A borderless inset with the control radius.
pub fn inset<'a, M: 'a>(
    look: &Look,
    fill: InsetFill,
    content: impl Into<iced::Element<'a, M>>,
) -> container::Container<'a, M> {
    let color = match fill {
        InsetFill::Well => look.p.well,
        InsetFill::Surface => look.p.surface,
    };
    filled(color, super::tokens::R_CONTROL, content)
}

/// The borderless raised card under a reply.
pub fn reply_card<'a, M: 'a>(
    look: &Look,
    content: impl Into<iced::Element<'a, M>>,
) -> container::Container<'a, M> {
    let fill = if look.light {
        look.fill_neutral
    } else {
        look.p.raised
    };
    filled(fill, super::tokens::R_CARD, content)
}

fn filled<'a, M: 'a>(
    color: Color,
    radius: f32,
    content: impl Into<iced::Element<'a, M>>,
) -> container::Container<'a, M> {
    container(content).style(move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
}
