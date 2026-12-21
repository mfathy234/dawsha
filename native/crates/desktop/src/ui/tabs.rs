//! Underline tabs: switching between documents or panels.

use super::look::Look;
use super::tokens::*;
use super::typo::Role;
use iced::alignment::Vertical;
use iced::border::Radius;
use iced::widget::{column, container, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// One tab: its label, whether it is open, and the message that opens it.
pub struct Tab<'a, M> {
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
        extra: None,
        selected,
        on_press,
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
    for item in items {
        let selected = item.selected;
        let mut label = row![super::typo::plain(Role::Label, item.label)]
            .spacing(6)
            .align_y(Vertical::Center);
        if let Some(extra) = item.extra {
            label = label.push(extra);
        }
        let accent = look.p.accent;
        let underline = container(Space::new().width(Length::Fill).height(Length::Fixed(2.0)))
            .style(move |_| container::Style {
                background: Some(Background::Color(if selected {
                    accent
                } else {
                    Color::TRANSPARENT
                })),
                border: Border {
                    radius: 1.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });
        let face = column![
            container(label)
                .height(Length::Fill)
                .align_y(Vertical::Center)
                .padding(Padding::from([0.0, SP3])),
            underline
        ];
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
    strip.into()
}
