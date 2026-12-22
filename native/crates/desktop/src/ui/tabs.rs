//! Underline tabs: switching between documents or panels, and the rounded tabs of the Tools page.

use super::look::Look;
use super::tokens::*;
use super::typo::Role;
use iced::alignment::Vertical;
use iced::border::Radius;
use iced::widget::{container, row};
use iced::{Background, Border, Color, Element, Length, Padding};

/// One tab: its label, whether it is open, and the message that opens it.
pub struct Tab<'a, M> {
    /// An optional leading icon or marker.
    pub lead: Option<Element<'a, M>>,
    /// The tab's label.
    pub label: String,
    /// An optional trailing element (a counter chip, a close button).
    pub extra: Option<Element<'a, M>>,
    /// Whether this tab is open.
    pub selected: bool,
    /// Opens the tab.
    pub on_press: M,
}

/// A tab saying `label`.
pub fn tab<'a, M>(label: impl Into<String>, selected: bool, on_press: M) -> Tab<'a, M> {
    Tab {
        label: label.into(),
        lead: None,
        extra: None,
        selected,
        on_press,
    }
}

impl<'a, M> Tab<'a, M> {
    /// Adds a leading icon or marker to the tab label.
    pub fn lead(mut self, lead: impl Into<Element<'a, M>>) -> Self {
        self.lead = Some(lead.into());
        self
    }
}

/// A row of underline tabs. `filled` gives the open tab a surface fill; otherwise only the underline.
pub fn tabs<'a, M: Clone + 'a>(
    look: &Look,
    filled: bool,
    items: Vec<Tab<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let mut strip = row![].spacing(SP_H).align_y(Vertical::Bottom);
    let chosen = items.iter().position(|item| item.selected);
    for item in items {
        let selected = item.selected;
        let mut label = row![].spacing(6).align_y(Vertical::Center);
        if let Some(lead) = item.lead {
            label = label.push(lead);
        }
        label = label.push(super::typo::plain(Role::Label, item.label));
        if let Some(extra) = item.extra {
            label = label.push(extra);
        }
        let face = container(label)
            .height(Length::Fill)
            .align_y(Vertical::Center)
            .padding(Padding::from([0.0, SP3]));
        strip = strip.push(
            super::press::press(face)
                .height(Length::Fixed(H_XL))
                .padding(0)
                .on_press(item.on_press)
                .style(move |_, status| {
                    let bg = match (selected, status) {
                        (true, _) if filled => look.p.surface,
                        (false, iced::widget::button::Status::Hovered) => look.hover,
                        (false, iced::widget::button::Status::Pressed) => look.press,
                        _ => Color::TRANSPARENT,
                    };
                    iced::widget::button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: if selected || status != iced::widget::button::Status::Active {
                            look.p.text
                        } else {
                            look.p.text2
                        },
                        border: Border {
                            radius: Radius {
                                top_left: R_TILE,
                                top_right: R_TILE,
                                bottom_left: 0.0,
                                bottom_right: 0.0,
                            },
                            ..Border::default()
                        },
                        ..iced::widget::button::Style::default()
                    }
                }),
        );
    }
    let underline = super::slide::Mark::Underline {
        color: look.p.accent,
        height: 2.0,
        inset: 0.0,
    };
    super::slide::slide(strip, chosen, underline).into()
}

/// Rounded tabs side by side; the open one carries a 2 px accent line that follows its corners.
pub fn pill_tabs<'a, M: Clone + 'a>(
    look: &Look,
    items: Vec<Tab<'a, M>>,
    tight: bool,
) -> Element<'a, M> {
    let side = if tight { SP2 } else { 14.0 };
    let look = *look;
    let mut strip = row![].align_y(Vertical::Center);
    for item in items {
        let selected = item.selected;
        let mut label = row![].spacing(6).align_y(Vertical::Center);
        if let Some(lead) = item.lead {
            label = label.push(lead);
        }
        label = label.push(super::typo::plain(Role::Label, item.label));
        let face = container(label)
            .height(Length::Fill)
            .align_y(Vertical::Center)
            .padding(Padding::from([0.0, side]));
        let fill = move |color: Color| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: R_TILE.into(),
                ..Border::default()
            },
            ..container::Style::default()
        };
        let face: Element<'a, M> = if selected {
            container(
                container(face)
                    .height(Length::Fill)
                    .style(move |_| fill(look.p.surface)),
            )
            .height(Length::Fill)
            .padding(Padding {
                bottom: 2.0,
                ..Padding::ZERO
            })
            .style(move |_| fill(look.p.accent))
            .into()
        } else {
            face.into()
        };
        strip = strip.push(
            super::press::press(face)
                .height(Length::Fixed(H_LG))
                .padding(0)
                .on_press(item.on_press)
                .style(move |_, status| {
                    use iced::widget::button::Status::{Hovered, Pressed};
                    let bg = match (selected, status) {
                        (false, Hovered) => look.hover,
                        (false, Pressed) => look.press,
                        _ => Color::TRANSPARENT,
                    };
                    iced::widget::button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: if selected || matches!(status, Hovered | Pressed) {
                            look.p.text
                        } else {
                            look.p.text2
                        },
                        border: Border {
                            radius: R_TILE.into(),
                            ..Border::default()
                        },
                        ..iced::widget::button::Style::default()
                    }
                }),
        );
    }
    strip.into()
}
