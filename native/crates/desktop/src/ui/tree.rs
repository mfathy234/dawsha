//! A compact tree of names (tables and their columns) and the full-width picker above it.

use super::icons::{self, Icon};
use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::widget::{container, mouse_area, row, Space};
use iced::{mouse, Background, Border, Element, Length, Padding};

/// Height of one tree row.
pub const TREE_ROW: f32 = 29.0;

/// One row of the tree.
pub struct TreeRow<M> {
    /// Open state and the message of the unfold arrow, when the row can unfold.
    pub arrow: Option<(bool, M)>,
    /// Indent in pixels.
    pub indent: f32,
    /// Leading icon.
    pub icon: Icon,
    /// Name.
    pub label: String,
    /// Small text at the end.
    pub detail: String,
    /// Whether the row is the shown one.
    pub selected: bool,
    /// Sent on press.
    pub on_press: Option<M>,
    /// Sent on double press.
    pub on_double: Option<M>,
    /// Sent on right press.
    pub on_right: Option<M>,
}

/// Draws one tree row.
pub fn tree_row<'a, M: Clone + 'a>(look: &Look, item: TreeRow<M>) -> Element<'a, M> {
    let arrow: Element<'a, M> = match item.arrow {
        Some((open, message)) => super::icon_btn(
            look,
            if open {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            },
            "Show columns",
            super::IconSize::Sm,
            false,
            Some(message),
        ),
        None => Space::new().width(Length::Fixed(H_SM)).into(),
    };
    let ink = if item.selected {
        Ink::Accent
    } else {
        Ink::Text
    };
    let mut words = row![
        super::icon_ink(look, item.icon, ICON_SM, Ink::Text2),
        super::http_kit::elided(look, Role::Body, ink, None, item.label),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if !item.detail.is_empty() {
        words = words.push(line(look, Role::Caption, Ink::Text3, item.detail));
    }
    let mut area = mouse_area(
        container(words)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .interaction(mouse::Interaction::Pointer);
    let press = item.on_press.clone();
    if let Some(message) = item.on_press {
        area = area.on_press(message);
    }
    if let Some(message) = item.on_right {
        area = area.on_right_press(message);
    }
    if let Some(message) = item.on_double {
        area = area.on_double_click(message);
    }
    let selected = item.selected;
    let hover = look.hover;
    let soft = look.accent_soft;
    super::press::press(
        container(
            row![Space::new().width(Length::Fixed(item.indent)), arrow, area]
                .spacing(SP1)
                .align_y(Vertical::Center),
        )
        .height(Length::Fill)
        .align_y(Vertical::Center),
    )
    .row()
    .width(Length::Fill)
    .height(Length::Fixed(TREE_ROW))
    .padding(Padding {
        right: SP2,
        ..Padding::ZERO
    })
    .on_press_maybe(press)
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(match status {
            _ if selected => soft,
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => hover,
            _ => iced::Color::TRANSPARENT,
        })),
        border: Border {
            radius: R_CONTROL.into(),
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    })
    .into()
}

/// A full-width picker: icon, the current name and a chevron.
pub fn picker<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    label: &str,
    on_press: M,
) -> Element<'a, M> {
    let face = row![
        super::icon_ink(look, icon, ICON_SM, Ink::Text2),
        container(line(look, Role::Label, Ink::Text, label.to_owned()))
            .width(Length::Fill)
            .clip(true),
        super::icon_ink(look, icons::CHEVRON_DOWN, ICON_SM, Ink::Text2),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let look = *look;
    super::press::press(
        container(face)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(H_LG))
    .padding(Padding::from([0.0, SP3]))
    .on_press_maybe(Some(on_press))
    .style(move |_, status| {
        let paint = super::button::paint(&look, super::Kind::Default, status);
        super::button::style(paint, R_PILL.into())
    })
    .into()
}
