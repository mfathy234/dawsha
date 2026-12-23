//! Session tag colours in their menu rows, and the round colour choices of a project.

use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use crate::care::Tag;
use iced::alignment::Vertical;
use iced::widget::{container, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

fn hex(value: u32) -> Color {
    let [_, r, g, b] = value.to_be_bytes();
    Color::from_rgb8(r, g, b)
}

/// The colour of a tag's word on this theme's surfaces.
pub fn tag_color(look: &Look, tag: Tag) -> Color {
    shade(tag, look.light)
}

/// The colour of a tag's word on the focused pane's header, which is dark in every theme.
pub fn anchor_tag_color(tag: Tag) -> Color {
    shade(tag, false)
}

fn shade(tag: Tag, on_light: bool) -> Color {
    let (dark, light) = match tag {
        Tag::Bug => (0xd6b392, 0x7d4f33),
        Tag::Feature => (0x98c7b0, 0x2f6a50),
        Tag::Review => (0xb4acdc, 0x5d5190),
        Tag::Research => (0x96b9db, 0x33608f),
        Tag::Docs => (0xc6c0a8, 0x5d5942),
    };
    hex(if on_light { light } else { dark })
}

/// The menu row "Tag as Bug", the word in the tag's colour and a check when it is the session's.
pub fn menu_tag<'a, M: Clone + 'a>(
    look: &Look,
    tag: Tag,
    checked: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let mut content = row![
        line(&look, Role::Body, Ink::Text, "Tag as "),
        container(line(&look, Role::Body, Ink::Text, tag.label()).color(tag_color(&look, tag)))
            .width(Length::Fill),
    ]
    .align_y(Vertical::Center);
    if checked {
        content = content.push(super::icon_sized(
            super::icons::CHECK,
            ICON_SM,
            look.p.text2,
        ));
    }
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(H_LG))
    .padding(Padding::from([0.0, 10.0]))
    .on_press(on_press)
    .style(move |_, status| super::menu::item_style(&look, false, status))
    .into()
}

/// One round colour choice; the current one has a ring around it.
pub fn color_dot<'a, M: Clone + 'a>(
    look: &Look,
    color: u32,
    chosen: bool,
    on_press: M,
) -> Element<'a, M> {
    let ring = look.p.text;
    let fill = hex(color);
    let dot = container(Space::new())
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: 9.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    super::press::press(container(dot).center_x(Length::Fill).center_y(Length::Fill))
        .width(Length::Fixed(26.0))
        .height(Length::Fixed(26.0))
        .padding(0)
        .on_press(on_press)
        .style(move |_, _| iced::widget::button::Style {
            border: Border {
                color: if chosen { ring } else { Color::TRANSPARENT },
                width: 2.0,
                radius: 13.0.into(),
            },
            ..iced::widget::button::Style::default()
        })
        .into()
}
