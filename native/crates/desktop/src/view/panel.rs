//! The right side panel: a title, design-system tabs and the open tab's content.

use super::accounts::accounts_body;
use super::recordings::recordings_body;
use super::session::session_body;
use super::skills::skills_body;
use super::usage::usage_body;
use crate::app::{App, Msg};
use crate::panel::PanelTab;
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role};
use iced::widget::{column, row};
use iced::Element;

/// The panel with its tabs and active content.
pub(super) fn panel(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let header = row![
        ui::t(&look, Role::SectionTitle, "Session panel"),
        ui::btn(&look, Kind::Ghost, "Close").on_press(Msg::TogglePanel),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center);
    let tabs = ui::tabs(
        &look,
        false,
        vec![
            ui::tab(
                "Accounts",
                app.panel.tab == PanelTab::Accounts,
                Msg::SelectTab(PanelTab::Accounts),
            ),
            ui::tab(
                "Usage",
                app.panel.tab == PanelTab::Usage,
                Msg::SelectTab(PanelTab::Usage),
            ),
            ui::tab(
                "Skills",
                app.panel.tab == PanelTab::Skills,
                Msg::SelectTab(PanelTab::Skills),
            ),
            ui::tab(
                "Session",
                app.panel.tab == PanelTab::Session,
                Msg::SelectTab(PanelTab::Session),
            ),
            ui::tab(
                "Recordings",
                app.panel.tab == PanelTab::Recordings,
                Msg::SelectTab(PanelTab::Recordings),
            ),
        ],
    );
    let body = match app.panel.tab {
        PanelTab::Accounts => accounts_body(app, p),
        PanelTab::Usage => usage_body(app, p),
        PanelTab::Skills => skills_body(app, p),
        PanelTab::Session => session_body(app, p),
        PanelTab::Recordings => recordings_body(app, p),
    };
    ui::side_panel(
        &look,
        header.into(),
        column![tabs, body].spacing(ui::tokens::SP3).into(),
        None,
    )
}

/// A muted line of text for empty and loading states.
pub(super) fn note<'a>(message: impl Into<String>, p: Palette) -> iced::widget::Column<'a, Msg> {
    let look = Look::new(p);
    iced::widget::Column::new().push(ui::t(&look, Role::Secondary, message.into()))
}
