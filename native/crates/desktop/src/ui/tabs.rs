//! Underline tabs: switching between documents or panels.

use super::look::Look;
use super::tokens::*;
use super::typo::Role;
use iced::alignment::{Horizontal, Vertical};
use iced::border::Radius;
use iced::widget::{container, row};
use iced::{Background, Border, Color, Element, Length, Padding};

/// One tab: its label, whether it is open, and the message that opens it.
pub struct Tab<'a, M> {
    /// The tab's label.
    pub label: String,
    /// An optional trailing element (a counter chip, a close button).
    pub extra: Option<Element<'a, M>>,
    /// An optional leading mark.
    pub lead: Option<Element<'a, M>>,
    /// Draws the label in italics.
    pub italic: bool,
    /// Whether this tab is open.
    pub selected: bool,
    /// Opens the tab.
    pub on_press: Option<M>,
}

/// A tab saying `label`.
pub fn tab<'a, M>(label: impl Into<String>, selected: bool, on_press: M) -> Tab<'a, M> {
    tab_maybe(label, selected, Some(on_press))
}

/// A tab that can be disabled while a document has an unsaved edit.
pub fn tab_maybe<'a, M>(
    label: impl Into<String>,
    selected: bool,
    on_press: Option<M>,
) -> Tab<'a, M> {
    Tab {
        label: label.into(),
        extra: None,
        lead: None,
        italic: false,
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
    tabs_with_width(look, filled, false, items)
}

/// A row of underline tabs that share the available width equally.
pub fn tabs_fill<'a, M: Clone + 'a>(
    look: &Look,
    filled: bool,
    items: Vec<Tab<'a, M>>,
) -> Element<'a, M> {
    tabs_with_width(look, filled, true, items)
}

fn tabs_with_width<'a, M: Clone + 'a>(
    look: &Look,
    filled: bool,
    equal_width: bool,
    items: Vec<Tab<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let mut strip = row![].spacing(SP_H).align_y(Vertical::Bottom);
    let chosen = items.iter().position(|item| item.selected);
    for item in items {
        let selected = item.selected;
        let mut words = super::typo::plain(Role::Label, item.label);
        if item.italic {
            // The bundled interface font has no italic face, so a system one stands in.
            words = words.font(iced::Font {
                family: iced::font::Family::Name("Segoe UI"),
                style: iced::font::Style::Italic,
                weight: iced::font::Weight::Medium,
                ..iced::Font::DEFAULT
            });
        }
        let mut label = row![].spacing(6).align_y(Vertical::Center);
        if let Some(lead) = item.lead {
            label = label.push(lead);
        }
        label = label.push(words);
        if let Some(extra) = item.extra {
            label = label.push(extra);
        }
        let face = container(label)
            .height(Length::Fill)
            .width(if equal_width {
                Length::FillPortion(1)
            } else {
                Length::Shrink
            })
            .align_x(if equal_width {
                Horizontal::Center
            } else {
                Horizontal::Left
            })
            .align_y(Vertical::Center)
            .padding(Padding::from([0.0, SP3]));
        strip = strip.push(
            super::press::press(face)
                .height(Length::Fixed(H_XL))
                .width(if equal_width {
                    Length::FillPortion(1)
                } else {
                    Length::Shrink
                })
                .padding(0)
                .on_press_maybe(item.on_press)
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
    let strip_width = if equal_width {
        Length::Fill
    } else {
        Length::Shrink
    };
    super::slide::slide(strip.width(strip_width), chosen, underline).into()
}

/// One tab of the side panel: an icon over a short word.
pub struct PanelTabItem<M> {
    /// The picture above the word.
    pub icon: super::icons::Icon,
    /// One word.
    pub label: &'static str,
    /// Whether this is the open tab.
    pub selected: bool,
    /// Opens the tab.
    pub on_press: M,
}

/// The side panel's tabs: equal shares of the width, so none is ever cut off.
pub fn panel_tabs<'a, M: Clone + 'a>(look: &Look, items: Vec<PanelTabItem<M>>) -> Element<'a, M> {
    let look = *look;
    let chosen = items.iter().position(|item| item.selected);
    let mut strip = row![].width(Length::Fill);
    for item in items {
        let selected = item.selected;
        let ink = if selected { look.p.text } else { look.p.text2 };
        let face = container(
            iced::widget::column![
                super::icon_sized(item.icon, ICON_MD, ink),
                super::typo::plain(Role::Caption, item.label),
            ]
            .spacing(SP1)
            .align_x(Horizontal::Center),
        )
        .center(Length::Fill);
        strip = strip.push(
            super::press::press(face)
                .width(Length::FillPortion(1))
                .height(Length::Fixed(PANEL_TAB))
                .padding(0)
                .on_press(item.on_press)
                .style(move |_, status| {
                    use iced::widget::button::Status::{Hovered, Pressed};
                    iced::widget::button::Style {
                        background: Some(Background::Color(match status {
                            Hovered => look.hover,
                            Pressed => look.press,
                            _ => Color::TRANSPARENT,
                        })),
                        text_color: if selected || matches!(status, Hovered | Pressed) {
                            look.p.text
                        } else {
                            look.p.text2
                        },
                        border: Border {
                            radius: R_CONTROL.into(),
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
        inset: SP2,
    };
    super::slide::slide(strip, chosen, underline).into()
}
