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
    tabs_with_width(look, filled.then_some(look.p.surface), false, true, items)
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
    tabs_with_width(look, filled.then_some(look.p.surface), true, true, items)
}

fn tabs_with_width<'a, M: Clone + 'a>(
    look: &Look,
    fill: Option<Color>,
    equal_width: bool,
    marked: bool,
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
        fill: look.tab_fill,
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

const PANEL_TAB_PAD: f32 = 6.0;
const PANEL_TAB_GAP: f32 = SP1;
/// The row's room at each side; the card's own edge takes the tenth pixel.
const PANEL_STRIP_SIDE: f32 = 9.0;
/// The arrow on More and the gap before it.
const MORE_ARROW: f32 = 14.0;

/// One tab of the side panel: a word, with its count beside it.
#[derive(Clone)]
pub struct PanelTabItem<M> {
    pub label: &'static str,
    /// Whether this is the open tab.
    pub selected: bool,
    /// What waits in the tab; empty for none.
    pub count: String,
    /// Opens the tab.
    pub on_press: M,
}

/// Which tabs stay in the row when they are `widths` wide and More is `more` wide: all of them when they fit,
/// else they fold from the end until the rest and More do. The open tab always stays.
pub fn kept_tabs(widths: &[f32], more: f32, room: f32, open: usize) -> Vec<bool> {
    let mut kept = vec![true; widths.len()];
    let mut used: f32 = widths.iter().sum();
    if used <= room {
        return kept;
    }
    used += more;
    for at in (0..widths.len()).rev() {
        if used <= room {
            break;
        }
        if at != open {
            kept[at] = false;
            used -= widths[at];
        }
    }
    kept
}

fn words_width(label: &str, count: &str) -> f32 {
    let mut width =
        super::typo::text_width(label, Role::Secondary, Some(super::fonts::ui_medium()))
            + 2.0 * PANEL_TAB_PAD;
    if !count.is_empty() {
        width += PANEL_TAB_GAP + super::typo::text_width(count, Role::Secondary, None);
    }
    width
}

/// The side panel's tabs in one row of words. Those that do not fit fold into More, whose list shows while
/// `open` is true; `toggle` opens and closes it.
pub fn panel_tabs<'a, M: Clone + 'a>(
    look: &Look,
    items: Vec<PanelTabItem<M>>,
    open: bool,
    toggle: M,
) -> Element<'a, M> {
    let look = *look;
    let strip =
        iced::widget::responsive(move |size| panel_strip(look, &items, size.width, open, &toggle))
            .height(Length::Fixed(H_MD));
    container(strip)
        .padding(Padding {
            top: 0.0,
            right: PANEL_STRIP_SIDE,
            bottom: SP2,
            left: PANEL_STRIP_SIDE,
        })
        .into()
}

fn panel_strip<'a, M: Clone + 'a>(
    look: Look,
    items: &[PanelTabItem<M>],
    room: f32,
    open: bool,
    toggle: &M,
) -> Element<'a, M> {
    let widths = items
        .iter()
        .map(|item| words_width(item.label, &item.count))
        .collect::<Vec<_>>();
    let selected = items.iter().position(|item| item.selected).unwrap_or(0);
    // Room for a count beside More, whichever folded tab it comes from.
    let widest_count = items
        .iter()
        .map(|item| item.count.as_str())
        .max_by_key(|count| count.len());
    let more = words_width("More", widest_count.unwrap_or("")) + MORE_ARROW;
    let kept = kept_tabs(&widths, more, room, selected);
    let mut strip = row![];
    let mut chosen = None;
    let shown = items.iter().zip(&kept).filter(|(_, kept)| **kept);
    for (at, (item, _)) in shown.enumerate() {
        if item.selected {
            chosen = Some(at);
        }
        strip = strip.push(panel_tab(
            look,
            item.label,
            &item.count,
            item.selected,
            false,
            item.on_press.clone(),
        ));
    }
    let folded = items
        .iter()
        .zip(&kept)
        .filter(|(_, kept)| !**kept)
        .map(|(item, _)| item)
        .collect::<Vec<_>>();
    if !folded.is_empty() {
        let count = folded
            .iter()
            .find(|item| !item.count.is_empty())
            .map_or("", |item| item.count.as_str());
        let button = panel_tab(look, "More", count, false, true, toggle.clone());
        let menu = open.then(|| {
            let entries = folded
                .iter()
                .map(|item| {
                    let count = (!item.count.is_empty()).then(|| item.count.clone());
                    super::menu_item(
                        &look,
                        super::Lead::None,
                        item.label,
                        count,
                        false,
                        Some(item.on_press.clone()),
                    )
                })
                .collect();
            super::menu(&look, 180.0, entries)
        });
        strip = strip.push(super::anchored(button, menu, toggle.clone()));
    }
    let mark = super::slide::Mark::Pill {
        fill: look.tab_fill,
        edge: Color::TRANSPARENT,
        radius: R_CONTROL,
    };
    super::slide::slide(strip, chosen, mark).into()
}

fn panel_tab<'a, M: Clone + 'a>(
    look: Look,
    label: &'static str,
    count: &str,
    selected: bool,
    arrow: bool,
    on_press: M,
) -> Element<'a, M> {
    let mut words =
        row![super::typo::plain(Role::Secondary, label).font(super::fonts::ui_medium())]
            .spacing(PANEL_TAB_GAP)
            .align_y(Vertical::Center);
    if !count.is_empty() {
        words =
            words.push(super::typo::plain(Role::Secondary, count.to_string()).color(look.p.text3));
    }
    if arrow {
        words = words.push(super::icon_sized(
            super::icons::CHEVRON_DOWN,
            12.0,
            look.p.text2,
        ));
    }
    let face = container(words)
        .center_y(Length::Fill)
        .padding(Padding::from([0.0, PANEL_TAB_PAD]));
    super::press::press(face)
        .inset()
        .height(Length::Fixed(H_MD))
        .padding(0)
        .key(("panel-tab", label))
        .on_press(on_press)
        .style(move |_, status| {
            use iced::widget::button::Status::{Hovered, Pressed};
            iced::widget::button::Style {
                background: Some(Background::Color(match status {
                    Hovered if !selected => look.hover,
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
        })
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
            super::http_kit::opened(look.tab_fill, R_TILE.into(), face)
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
