//! Tabs: switching between documents or panels, and the rounded tabs of the Tools page.

use super::look::Look;
use super::tokens::*;
use super::typo::Role;
use iced::alignment::{Horizontal, Vertical};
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
    /// Draws the label in italics.
    pub italic: bool,
    /// Whether this tab is open.
    pub selected: bool,
    /// Opens the tab.
    pub on_press: Option<M>,
    /// Sent when the pointer enters and leaves the tab, for tabs that can be dragged.
    pub on_hover: Option<(M, M)>,
    /// What a right click does.
    pub on_right: Option<M>,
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
        lead: None,
        extra: None,
        italic: false,
        selected,
        on_press,
        on_hover: None,
        on_right: None,
    }
}

impl<'a, M> Tab<'a, M> {
    /// Adds a leading icon or marker to the tab label.
    pub fn lead(mut self, lead: impl Into<Element<'a, M>>) -> Self {
        self.lead = Some(lead.into());
        self
    }
}

/// A row of tabs, the open one on a soft fill.
pub fn tabs<'a, M: Clone + 'a>(
    look: &Look,
    filled: bool,
    items: Vec<Tab<'a, M>>,
) -> Element<'a, M> {
    tabs_with_width(look, filled.then_some(look.card_fill()), false, true, items)
}

/// Tabs over open files: the open one takes `fill`, the colour of the page it belongs to.
pub fn file_tabs<'a, M: Clone + 'a>(
    look: &Look,
    fill: Color,
    items: Vec<Tab<'a, M>>,
) -> Element<'a, M> {
    tabs_with_width(look, Some(fill), false, false, items)
}

/// A row of tabs that share the available width equally.
pub fn tabs_fill<'a, M: Clone + 'a>(
    look: &Look,
    filled: bool,
    items: Vec<Tab<'a, M>>,
) -> Element<'a, M> {
    tabs_with_width(look, filled.then_some(look.card_fill()), true, true, items)
}

fn tabs_with_width<'a, M: Clone + 'a>(
    look: &Look,
    fill: Option<Color>,
    equal_width: bool,
    marked: bool,
    items: Vec<Tab<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let opened = look.open_colors((look.tab_fill, look.p.text));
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
        let button: Element<'a, M> = super::press::press(face)
            .inset()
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
                    (true, _) => fill.filter(|_| !marked).unwrap_or(Color::TRANSPARENT),
                    (false, iced::widget::button::Status::Hovered) => look.hover,
                    (false, iced::widget::button::Status::Pressed) => look.press,
                    _ => Color::TRANSPARENT,
                };
                iced::widget::button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: if selected && marked {
                        opened.1
                    } else if selected || status != iced::widget::button::Status::Active {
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
            })
            .into();
        let button = match item.on_right {
            Some(message) => iced::widget::mouse_area(button)
                .on_right_press(message)
                .into(),
            None => button,
        };
        strip = strip.push(match item.on_hover {
            Some((enter, exit)) => iced::widget::mouse_area(button)
                .on_enter(enter)
                .on_exit(exit)
                .into(),
            None => button,
        });
    }
    let mark = super::slide::Mark::Tab {
        fill: opened.0,
        edge: look.open_edge(),
        inset: SP1,
    };
    let strip_width = if equal_width {
        Length::Fill
    } else {
        Length::Shrink
    };
    let chosen = chosen.filter(|_| marked);
    super::slide::slide(strip.width(strip_width), chosen, mark).into()
}

/// The least room between two words of the side panel's tabs.
const LABEL_GAP: f32 = 6.0;

/// One tab of the side panel: an icon over a short word.
#[derive(Clone)]
pub struct PanelTabItem<M> {
    /// The picture above the word.
    pub icon: super::icons::Icon,
    /// One word.
    pub label: &'static str,
    /// Whether this is the open tab.
    pub selected: bool,
    /// What waits in the tab; empty for none.
    pub count: String,
    /// Opens the tab.
    pub on_press: M,
}

/// The side panel's tabs: equal shares of the width, so none is ever cut off. When two words would
/// touch, only the open tab keeps its word and the others say theirs in a tooltip.
pub fn panel_tabs<'a, M: Clone + 'a>(look: &Look, items: Vec<PanelTabItem<M>>) -> Element<'a, M> {
    let look = *look;
    container(iced::widget::responsive(move |size| {
        let share = (size.width - 2.0 * SP_H) / items.len().max(1) as f32;
        let wide = |item: &PanelTabItem<M>| super::typo::text_width(item.label, Role::Tab, None);
        let words = items
            .windows(2)
            .all(|pair| share - (wide(&pair[0]) + wide(&pair[1])) / 2.0 >= LABEL_GAP);
        panel_strip(look, items.clone(), words)
    }))
    .height(Length::Fixed(PANEL_TAB))
    .into()
}

fn panel_strip<'a, M: Clone + 'a>(
    look: Look,
    items: Vec<PanelTabItem<M>>,
    words: bool,
) -> Element<'a, M> {
    let opened = look.open_colors((look.tab_fill, look.p.text));
    let chosen = items.iter().position(|item| item.selected);
    // Words of a wide face take their share of the room.
    let shares: Vec<u16> = items
        .iter()
        .map(|item| match look.sharp() && words {
            true => super::typo::text_width(item.label, Role::Tab, None) as u16 + 10,
            false => 1,
        })
        .collect();
    let mut strip = row![].width(Length::Fill);
    for (item, share) in items.into_iter().zip(shares) {
        let selected = item.selected;
        let ink = if selected { opened.1 } else { look.p.text2 };
        let mut top = row![super::icon_sized(item.icon, ICON_MD, ink)]
            .spacing(SP_H)
            .align_y(iced::alignment::Vertical::Center);
        if !item.count.is_empty() {
            let count =
                super::typo::plain(Role::Caption, item.count).color(if selected && look.sharp() {
                    opened.1
                } else {
                    look.accent_ink
                });
            top = top.push(count);
        }
        let mut face = iced::widget::column![top]
            .spacing(SP1)
            .align_x(Horizontal::Center);
        face = if words || selected {
            face.push(super::typo::plain(Role::Tab, item.label))
        } else {
            // Keeps the icons of all tabs on one line.
            face.push(iced::widget::Space::new().height(Length::Fixed(Role::Tab.metrics().1)))
        };
        let face = container(face).center(Length::Fill);
        let tab: Element<'a, M> = super::press::press(face)
            .inset()
            .width(Length::FillPortion(share))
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
                    text_color: if selected {
                        opened.1
                    } else if matches!(status, Hovered | Pressed) {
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
            })
            .into();
        strip = strip.push(if words || selected {
            tab
        } else {
            container(super::tip_on(&look, tab, item.label))
                .width(Length::FillPortion(share))
                .into()
        });
    }
    let mark = super::slide::Mark::Tab {
        fill: opened.0,
        edge: look.open_edge(),
        inset: SP_H,
    };
    container(super::slide::slide(strip, chosen, mark))
        .padding(iced::Padding::from([0.0, SP_H]))
        .into()
}

/// Rounded tabs side by side; the open one is filled like the HTTP side tabs.
pub fn pill_tabs<'a, M: Clone + 'a>(
    look: &Look,
    items: Vec<Tab<'a, M>>,
    tight: bool,
) -> Element<'a, M> {
    let side = if tight { SP2 } else { 14.0 };
    let look = *look;
    let opened = look.open_colors((look.tab_fill, look.p.text));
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
        let face: Element<'a, M> = if selected {
            super::http_kit::opened(opened.0, R_TILE.into(), face)
        } else {
            face.into()
        };
        strip = strip.push(
            super::press::press(face)
                .inset()
                .height(Length::Fixed(H_LG))
                .padding(0)
                .on_press_maybe(item.on_press)
                .style(move |_, status| {
                    use iced::widget::button::Status::{Hovered, Pressed};
                    let bg = match (selected, status) {
                        (false, Hovered) => look.hover,
                        (false, Pressed) => look.press,
                        _ => Color::TRANSPARENT,
                    };
                    iced::widget::button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: if selected {
                            opened.1
                        } else if matches!(status, Hovered | Pressed) {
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
