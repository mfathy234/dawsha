//! The section marks and summary tiles of In this chat.

use super::look::{mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::widget::{button, column, container, row};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

const MARK: f32 = 26.0;

/// One number of the summary.
pub struct Stat {
    pub icon: super::icons::Icon,
    pub ink: Ink,
    pub value: String,
    pub label: &'static str,
    /// Nothing in the section, so the tile steps back.
    pub empty: bool,
    pub pill: Option<String>,
    /// Whether a changed number counts up.
    pub animate: bool,
}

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
    // A block of the ink itself on Front page and Pixel.
    let (fill, picture) = if look.sharp() && !empty {
        (look.ink(ink), look.p.bg)
    } else {
        (fill, look.ink(ink))
    };
    container(super::icon_sized(icon, ICON_SM, picture))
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

/// A card's head: one press target over the whole strip, `tall` high.
pub fn card_head<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    tall: f32,
    left: f32,
    on_press: M,
) -> Element<'a, M> {
    let hover = look.hover;
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center),
    )
    .row()
    .width(Length::Fill)
    .height(Length::Fixed(tall))
    .padding(Padding {
        top: 0.0,
        right: SP3,
        bottom: 0.0,
        left,
    })
    .on_press(on_press)
    .style(move |_, status| {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: over.then_some(Background::Color(hover)),
            border: Border {
                radius: R_CARD.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
    .into()
}

/// A tile of Front page or Pixel: one solid block, its number large over its name.
fn block<'a, M: Clone + 'a>(
    look: &Look,
    at: usize,
    stat: Stat,
    on_press: M,
    height: Length,
) -> Element<'a, M> {
    let own = look.tile_colors(at).filter(|_| !stat.empty);
    let (fill, ink) = own.unwrap_or((Color::TRANSPARENT, look.p.text3));
    let (size, line, font) = Role::Display.metrics();
    let number = super::live::count_up_sized((size, line), font, ink, stat.value, stat.animate);
    let mut content = column![
        row![number, super::icon_sized(stat.icon, ICON_MD, ink)].spacing(SP1),
        super::typo::fitted(look, Role::Action, ink, stat.label.to_string()),
    ]
    .spacing(SP1);
    if let Some(pill) = stat.pill {
        content = content.push(super::typo::plain(Role::Secondary, pill).color(ink));
    }
    let look = *look;
    super::press::press(container(content).center_y(height))
        .on_press(on_press)
        .width(Length::Fill)
        .height(height)
        .padding([10.0, SP3])
        .style(move |_, status| {
            let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let fill = match (own.is_some(), over) {
                (true, true) => mix(ink, fill, 10.0),
                (false, true) => look.hover,
                _ => fill,
            };
            button::Style {
                background: Some(Background::Color(fill)),
                border: if own.is_some() {
                    Border {
                        radius: look.tile_corner(0.0),
                        ..Border::default()
                    }
                } else {
                    Border {
                        color: look.soft_line(),
                        ..look.outlined(R_CONTROL)
                    }
                },
                ..button::Style::default()
            }
        })
        .into()
}

/// `height` is `Fill` for a tile that stands beside a taller one, so the row's tiles end on one line.
fn tile<'a, M: Clone + 'a>(look: &Look, stat: Stat, on_press: M, height: Length) -> Element<'a, M> {
    let (color, font) = if stat.empty {
        (look.p.text3, super::fonts::ui_medium())
    } else {
        (look.p.text, super::fonts::ui_semi())
    };
    let text = column![
        super::live::count_up(font, color, stat.value, stat.animate),
        super::fill_line(look, Role::Secondary, Ink::Text3, stat.label.to_string()),
    ]
    .spacing(2.0)
    .width(Length::Fill);
    let head = row![section_mark(look, stat.icon, stat.ink, stat.empty), text]
        .spacing(6.0)
        .align_y(Alignment::Center);
    let mut content = column![head].spacing(SP2);
    if let Some(pill) = stat.pill {
        content = content.push(super::counter(look, super::Tone::Accent, pill));
    }
    let empty = stat.empty;
    let look = *look;
    super::press::press(container(content).center_y(height))
        .on_press(on_press)
        .width(Length::Fill)
        .height(height)
        .padding([SP2, 5.0])
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let fill = match (empty, hovered) {
                (true, false) => Color::TRANSPARENT,
                (true, true) => look.hover,
                (false, false) => look.p.raised,
                (false, true) => look.p.pop,
            };
            button::Style {
                background: Some(Background::Color(fill)),
                border: Border {
                    color: if empty { look.line } else { look.ring },
                    width: 1.0,
                    radius: R_CONTROL.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
}

/// The tiles in rows of `across`, every tile as wide as the others.
pub fn stat_grid<'a, M: Clone + 'a>(
    look: &Look,
    stats: Vec<(Stat, M)>,
    across: usize,
) -> Element<'a, M> {
    let across = across.max(1);
    // The blocks of Front page stand against each other.
    let gap = if look.news() { 0.0 } else { SP2 };
    let mut grid = iced::widget::Column::new().spacing(gap);
    let mut stats = stats.into_iter();
    let mut at = 0;
    loop {
        let line: Vec<(Stat, M)> = stats.by_ref().take(across).collect();
        if line.is_empty() {
            break;
        }
        let tall = line.iter().any(|(stat, _)| stat.pill.is_some());
        let missing = across - line.len();
        let mut cells = row![].spacing(gap);
        for (stat, on_press) in line {
            let height = if tall && stat.pill.is_none() {
                Length::Fill
            } else {
                Length::Shrink
            };
            cells = cells.push(if look.sharp() {
                block(look, at, stat, on_press, height)
            } else {
                tile(look, stat, on_press, height)
            });
            at += 1;
        }
        for _ in 0..missing {
            cells = cells.push(iced::widget::Space::new().width(Length::Fill));
        }
        grid = grid.push(cells.height(Length::Shrink));
    }
    grid.into()
}
