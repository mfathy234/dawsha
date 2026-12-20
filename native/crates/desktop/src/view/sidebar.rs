//! The session list on the left: one row per pane, with its status and a close button.

use crate::app::{App, Msg};
use crate::pane::Pane;
use crate::theme::{Palette, RADIUS_CONTROL, SIDEBAR};
use iced::widget::{button, container, row, text, Column};
use iced::{Background, Border, Color, Element, Length, Padding};

use super::widgets::{mark_view, row_style};

pub(super) fn sidebar(app: &App, p: Palette) -> Element<'_, Msg> {
    let mut list = Column::new().spacing(2).padding(Padding::from([10.0, 8.0]));
    list = list.push(
        container(text("SESSIONS").size(11).color(p.text3)).padding(Padding::from([0.0, 6.0])),
    );
    if app.panes.is_empty() {
        list = list.push(
            container(text("None running").size(12).color(p.text3))
                .padding(Padding::from([6.0, 6.0])),
        );
    }
    for (i, pane) in app.panes.iter().enumerate() {
        list = list.push(session_row(app, pane, i, p));
    }
    container(list)
        .width(Length::Fixed(SIDEBAR))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.chrome)),
            border: Border {
                color: p.line,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn session_row<'a>(app: &'a App, pane: &'a Pane, i: usize, p: Palette) -> Element<'a, Msg> {
    let focused = i == app.focused;
    let content = row![
        mark_view(pane.kind, app.settings.theme),
        text(pane.name.clone())
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        status_pill(pane, p),
        close_button(i, p),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    button(content)
        .width(Length::Fill)
        .padding(Padding::from([5.0, 6.0]))
        .style(move |_, status| row_style(p, status, focused))
        .on_press(Msg::Focus(i))
        .into()
}

fn status_pill(pane: &Pane, p: Palette) -> Element<'_, Msg> {
    let (label, color) = match pane.exit {
        Some(Some(0)) => ("Done".to_string(), p.text3),
        Some(Some(code)) => (format!("Exit {code}"), p.err),
        Some(None) => ("Ended".to_string(), p.text3),
        None if pane.offset > 0 => ("Scrolled".to_string(), p.needs),
        None => match pane.activity {
            Some(dawsha_status::rules::RuleState::Blocked) => ("Needs you".to_string(), p.needs),
            Some(dawsha_status::rules::RuleState::Working) => ("Working".to_string(), p.accent),
            Some(dawsha_status::rules::RuleState::Idle) => ("Idle".to_string(), p.text3),
            None => ("Live".to_string(), p.accent),
        },
    };
    container(text(label).size(11).color(color))
        .padding(Padding::from([1.0, 7.0]))
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.15, ..color })),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

pub(super) fn close_button<'a>(i: usize, p: Palette) -> Element<'a, Msg> {
    button(text("×").size(14).color(p.text3))
        .padding(Padding::from([0.0, 6.0]))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hovered.then_some(Background::Color(p.raised)),
                text_color: if hovered { p.err } else { p.text3 },
                border: Border {
                    radius: (RADIUS_CONTROL - 2.0).into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .on_press(Msg::AskClose(i))
        .into()
}
