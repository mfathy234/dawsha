//! The Mini window: every session with its status pill, and Pip's face. Clicking a row opens that
//! session in the main window.

use crate::app::{App, Msg};
use crate::mini::{self, Pill, Row};
use crate::settings::Theme;
use crate::theme::{palette, Palette, RADIUS_CONTROL};
use iced::widget::{button, column, container, row, scrollable, text, Column, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

use super::companion::{pip, pip_for};
use super::widgets::{bold, mark_view, row_style};

/// Pip's size in the Mini window's header, in pixels.
const PIP_SIZE: f32 = 36.0;

/// The Mini window's contents.
pub(super) fn mini_window(app: &App) -> Element<'_, Msg> {
    let p = palette(app.settings.theme, app.settings.accent);
    let rows = mini::rows(&app.panes);
    let summary = mini::summary(&rows);
    let mut list: Column<'static, Msg> = Column::new().spacing(4);
    if rows.is_empty() {
        list = list.push(text("No sessions running").size(13).color(p.text3));
    }
    for row in rows {
        list = list.push(session_row(row, app.settings.theme, p));
    }
    let mut header = row![column![
        text("Dawsha").size(14).font(bold()).color(p.text),
        text(summary).size(11).color(p.text3),
    ]
    .width(Length::Fill)]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    if app.settings.companion {
        header = header.push(pip(pip_for(app, std::time::Instant::now()), PIP_SIZE));
    }
    container(
        column![
            header,
            Space::new().height(Length::Fixed(4.0)),
            scrollable(list).height(Length::Fill)
        ]
        .spacing(8),
    )
    .padding(Padding::from([12.0, 12.0]))
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(p.chrome)),
        ..container::Style::default()
    })
    .into()
}

fn session_row(session: Row, theme: Theme, p: Palette) -> Element<'static, Msg> {
    let content = row![
        mark_view(session.kind, theme),
        text(session.title.clone())
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        pill(session.pill, p),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    button(content)
        .width(Length::Fill)
        .padding(Padding::from([5.0, 6.0]))
        .style(move |_, status| row_style(p, status, false))
        .on_press(Msg::MiniFocus(session.pane))
        .into()
}

fn pill(status: Pill, p: Palette) -> Element<'static, Msg> {
    let color = match status {
        Pill::NeedsYou => p.needs,
        Pill::Working => p.accent,
        Pill::Idle | Pill::Ended => p.text3,
    };
    container(text(status.label()).size(11).color(color))
        .padding(Padding::from([1.0, 7.0]))
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.15, ..color })),
            border: Border {
                radius: RADIUS_CONTROL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}
