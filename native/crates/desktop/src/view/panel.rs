//! The right side panel: a header with the two tabs and a close button, and the open tab's content under them.

use super::accounts::accounts_body;
use super::recordings::recordings_body;
use super::session::session_body;
use super::skills::skills_body;
use super::usage::usage_body;
use super::widgets::segment;
use crate::app::{App, Msg};
use crate::panel::PanelTab;
use crate::theme::{Palette, PANEL_WIDTH};
use iced::widget::{button, column, container, row, scrollable, text, Column, Space};
use iced::{Background, Element, Length, Padding};

/// Space between the panel's edge and its content.
const PADDING: f32 = 12.0;
/// Width of the panel's left border line.
const BORDER: f32 = 1.0;

pub(super) fn panel(app: &App, p: Palette) -> Element<'_, Msg> {
    let header = row![
        segment(
            "Accounts",
            app.panel.tab == PanelTab::Accounts,
            Msg::SelectTab(PanelTab::Accounts),
            p
        ),
        segment(
            "Usage",
            app.panel.tab == PanelTab::Usage,
            Msg::SelectTab(PanelTab::Usage),
            p
        ),
        segment(
            "Skills",
            app.panel.tab == PanelTab::Skills,
            Msg::SelectTab(PanelTab::Skills),
            p
        ),
        segment(
            "Session",
            app.panel.tab == PanelTab::Session,
            Msg::SelectTab(PanelTab::Session),
            p
        ),
        segment(
            "Recordings",
            app.panel.tab == PanelTab::Recordings,
            Msg::SelectTab(PanelTab::Recordings),
            p
        ),
        Space::new().width(Length::Fill),
        button(text("×").size(14).color(p.text3))
            .padding(Padding::from([0.0, 6.0]))
            .style(|_, _| button::Style::default())
            .on_press(Msg::TogglePanel),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    let body = match app.panel.tab {
        PanelTab::Accounts => accounts_body(app, p),
        PanelTab::Usage => usage_body(app, p),
        PanelTab::Skills => skills_body(app, p),
        PanelTab::Session => session_body(app, p),
        PanelTab::Recordings => recordings_body(app, p),
    };
    let content = container(
        column![header, scrollable(body).height(Length::Fill)]
            .spacing(12)
            .height(Length::Fill),
    )
    .width(Length::Fixed(PANEL_WIDTH - BORDER))
    .height(Length::Fill)
    .padding(PADDING)
    .style(move |_| container::Style {
        background: Some(Background::Color(p.raised)),
        ..container::Style::default()
    });
    let edge = container(Space::new())
        .width(Length::Fixed(BORDER))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.line)),
            ..container::Style::default()
        });
    row![edge, content]
        .height(Length::Fill)
        .width(Length::Fixed(PANEL_WIDTH))
        .into()
}

/// A muted line of text for empty and loading states.
pub(super) fn note<'a>(message: impl Into<String>, p: Palette) -> Column<'a, Msg> {
    Column::new().push(text(message.into()).size(12).color(p.text2))
}
