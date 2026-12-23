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

/// `height` is `Fill` for a tile that stands beside a taller one, so the row's tiles end on one line.
fn tile<'a, M: Clone + 'a>(look: &Look, stat: Stat, on_press: M, height: Length) -> Element<'a, M> {
    let ink = if stat.empty { Ink::Text3 } else { Ink::Text };
    let text = column![
        line(look, Role::DialogTitle, ink, stat.value),
        line(look, Role::Caption, Ink::Text3, stat.label),
    ];
    let head = row![section_mark(look, stat.icon, stat.ink, stat.empty), text]
        .spacing(6.0)
        .align_y(Alignment::Center);
    let mut content = column![head].spacing(6.0);
    if let Some(pill) = stat.pill {
        content = content.push(super::counter(look, super::Tone::Accent, pill));
    }
    let empty = stat.empty;
    let look = *look;
    super::press::press(container(content).center_y(height))
        .on_press(on_press)
        .width(Length::Fill)
        .height(height)
        .padding(Padding::from(SP2))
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

/// The tiles in rows of `across`; a short last row stretches to fill it.
pub fn stat_grid<'a, M: Clone + 'a>(
    look: &Look,
    stats: Vec<(Stat, M)>,
    across: usize,
) -> Element<'a, M> {
    let across = across.max(1);
    let mut grid = iced::widget::Column::new().spacing(SP2);
    let mut stats = stats.into_iter();
    loop {
        let line: Vec<(Stat, M)> = stats.by_ref().take(across).collect();
        if line.is_empty() {
            break;
        }
        let tall = line.iter().any(|(stat, _)| stat.pill.is_some());
        let mut cells = row![].spacing(SP2);
        for (stat, on_press) in line {
            let height = if tall && stat.pill.is_none() {
                Length::Fill
            } else {
                Length::Shrink
            };
            cells = cells.push(tile(look, stat, on_press, height));
        }
        grid = grid.push(cells.height(Length::Shrink));
    }
    grid.into()
}

/// Puts `content` at the end of a card-coloured strip `width` wide, hiding what lies under it.
pub fn cover<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    width: f32,
) -> Element<'a, M> {
    let fill = look.p.raised;
    container(content)
        .width(Length::Fixed(width))
        .align_right(Length::Fixed(width))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            ..container::Style::default()
        })
        .into()
}
