//! Small marks of lists: the tinted square, a connector's dot, a link and a count.

use super::look::{mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::widget::{button, container};
use iced::{Background, Border, Element, Length, Padding};

const MARK: f32 = 26.0;

/// The tinted square behind a section's icon.
pub fn section_mark<'a, M: 'a>(
    look: &Look,
    icon: super::icons::Icon,
    ink: Ink,
    empty: bool,
) -> Element<'a, M> {
    let (ink, fill) = if empty {
        (Ink::Text3, look.p.well)
    } else {
        (ink, mix(look.ink(ink), look.p.surface, 16.0))
    };
    container(super::icon_ink(look, icon, ICON_SM, ink))
        .width(Length::Fixed(MARK))
        .height(Length::Fixed(MARK))
        .center_x(Length::Fixed(MARK))
        .center_y(Length::Fixed(MARK))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A connector's state: a filled dot, or a ring for one that needs a look.
pub fn status_dot<'a, M: 'a>(look: &Look, ink: Ink, hollow: bool) -> Element<'a, M> {
    let color = look.ink(ink);
    let dot = container(iced::widget::Space::new())
        .width(Length::Fixed(8.0))
        .height(Length::Fixed(8.0))
        .style(move |_| container::Style {
            background: (!hollow).then_some(Background::Color(color)),
            border: Border {
                color,
                width: if hollow { 1.5 } else { 0.0 },
                radius: R_PILL.into(),
            },
            ..container::Style::default()
        });
    container(dot).center_x(Length::Fixed(16.0)).into()
}

/// An underlined link in running text.
pub fn link<'a, M: Clone + 'a>(look: &Look, label: &'static str, on_press: M) -> Element<'a, M> {
    let color = look.accent_ink;
    button(line(look, Role::Secondary, Ink::Accent, label))
        .padding(0)
        .on_press(on_press)
        .style(move |_, _| button::Style {
            text_color: color,
            ..button::Style::default()
        })
        .into()
}

/// The count at the end of a card's head, on its dark pill.
pub fn count_chip<'a, M: 'a>(look: &Look, count: String) -> Element<'a, M> {
    let fill = look.p.well;
    container(line(look, Role::Secondary, Ink::Text2, count).font(super::fonts::ui_medium()))
        .height(Length::Fixed(18.0))
        .padding(Padding::from([0.0, 7.0]))
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}
