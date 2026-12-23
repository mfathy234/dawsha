//! The flat pieces of a data page: a full-width pressable row, a quiet link, a tinted band for a
//! log line, a filled block without an edge and the round well before a row's name.

use super::icons::Icon;
use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{plain, Role};
use iced::alignment::Vertical;
use iced::widget::{container, row, stack, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// A full-width row of `height`. The selected one carries the accent wash and a 2 px edge.
pub fn table_row<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    height: f32,
    pad: f32,
    selected: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let press = super::press::press(
        container(content)
            .height(Length::Fill)
            .width(Length::Fill)
            .align_y(Vertical::Center),
    )
    .row()
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .padding(Padding::from([0.0, pad]))
    .on_press_maybe(on_press)
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(match (selected, status) {
            (true, _) => mix(look.p.accent, look.p.surface, 7.0),
            (false, iced::widget::button::Status::Hovered) => look.hover,
            (false, iced::widget::button::Status::Pressed) => look.press,
            _ => Color::TRANSPARENT,
        })),
        text_color: look.p.text,
        ..iced::widget::button::Style::default()
    });
    if !selected {
        return press.into();
    }
    let mark = container(Space::new().width(Length::Fixed(2.0)).height(Length::Fill))
        .style(move |_| fill_style(look.p.accent, 0.0));
    stack![press, row![mark].height(Length::Fixed(height))].into()
}

/// Text that opens something: mono, in the working blue, with no box round it.
pub fn link<'a, M: Clone + 'a>(look: &Look, label: String, on_press: M) -> Element<'a, M> {
    let look = *look;
    super::press::press(plain(Role::MonoSm, label))
        .padding(Padding::from([SP1, 0.0]))
        .on_press(on_press)
        .style(move |_, status| iced::widget::button::Style {
            background: None,
            text_color: match status {
                iced::widget::button::Status::Hovered => mix(look.p.text, look.p.working, 35.0),
                _ => look.p.working,
            },
            ..iced::widget::button::Style::default()
        })
        .into()
}

/// The round well holding the icon before a row's name.
pub fn well<'a, M: 'a>(look: &Look, icon: Icon) -> Element<'a, M> {
    let fill = look.p.raised;
    container(super::icon_sized(icon, ICON_MD, look.p.text2))
        .center_x(Length::Fixed(H_MD))
        .center_y(Length::Fixed(H_MD))
        .style(move |_| fill_style(fill, R_PILL))
        .into()
}

/// A band behind a log line: the error wash, or nothing.
pub fn line_band<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    error: bool,
) -> Element<'a, M> {
    let fill = if error {
        alpha(look.p.err, 7.0)
    } else {
        Color::TRANSPARENT
    };
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([3.0, 10.0]))
        .style(move |_| fill_style(fill, 0.0))
        .into()
}

/// A block filled with the bar colour (a graph, a side list), with no edge.
pub fn sunk<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    radius: f32,
) -> container::Container<'a, M> {
    let fill = look.p.chrome;
    container(content).style(move |_| fill_style(fill, radius))
}

/// The dot before a state word.
pub fn state_word<'a, M: 'a>(look: &Look, ink: Ink, word: String) -> Element<'a, M> {
    let color = look.ink(ink);
    row![
        container(Space::new().width(7).height(7)).style(move |_| fill_style(color, R_PILL)),
        super::typo::tc(look, Role::Secondary, ink, word)
    ]
    .spacing(7)
    .align_y(Vertical::Center)
    .into()
}

fn fill_style(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}
