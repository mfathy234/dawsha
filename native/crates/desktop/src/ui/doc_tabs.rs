//! Document tabs: icon, name and close button, the shown one carrying an accent line on top.

use super::icons::{self, Icon};
use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, mouse_area, row, scrollable, Space};
use iced::{mouse, Background, Element, Length, Padding};

/// What one tab shows and does.
pub struct DocTab<M> {
    /// Leading icon.
    pub icon: Icon,
    /// Name.
    pub title: String,
    /// Whether it is the shown one.
    pub active: bool,
    /// Sent on press.
    pub on_press: M,
    /// Sent on double press.
    pub on_keep: M,
    /// Sent by the close button.
    pub on_close: M,
}

fn tab<'a, M: Clone + 'a>(look: &Look, item: DocTab<M>) -> Element<'a, M> {
    let ink = if item.active { Ink::Text } else { Ink::Text2 };
    let face = row![
        super::icon_ink(look, item.icon, ICON_SM, ink),
        line(
            look,
            Role::Label,
            ink,
            super::typo::fit_text(&item.title, 32)
        ),
        super::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Close",
            super::IconSize::Sm,
            false,
            Some(item.on_close),
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let accent = if item.active {
        look.p.accent
    } else {
        iced::Color::TRANSPARENT
    };
    let surface = if item.active {
        look.p.surface
    } else {
        iced::Color::TRANSPARENT
    };
    let top = container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(2.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(accent)),
            ..container::Style::default()
        });
    let body = container(column![
        top,
        container(face)
            .height(Length::Fill)
            .align_y(Vertical::Center)
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: SP3,
                right: SP1,
            })
    ])
    .height(Length::Fixed(34.0))
    .width(Length::Shrink)
    .style(move |_| container::Style {
        background: Some(Background::Color(surface)),
        ..container::Style::default()
    });
    let pressed = item.on_press.clone();
    let area = mouse_area(body)
        .on_press(item.on_press)
        .on_double_click(item.on_keep)
        .interaction(mouse::Interaction::Pointer);
    super::focus::stop(area)
        .press(move || vec![pressed.clone()])
        .into()
}

/// The strip of open documents; it scrolls sideways when they do not fit.
pub fn doc_tabs<'a, M: Clone + 'a>(look: &Look, items: Vec<DocTab<M>>) -> Element<'a, M> {
    let tabs = items.into_iter().fold(row![], |line, item| {
        line.push(container(tab(look, item)).width(Length::Shrink))
            .push(super::seam_v(look))
    });
    scrollable(tabs.height(Length::Fixed(34.0)))
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ))
        .width(Length::Fill)
        .into()
}
