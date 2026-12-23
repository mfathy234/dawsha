//! The right side panel: a title, design-system tabs and the open tab's content.

use super::accounts::accounts_body;
use super::in_chat::in_chat_body;
use super::recordings::recordings_body;
use super::session::session_body;
use super::session_timeline::timeline_body;
use super::skills::skills_body;
use super::usage::usage_body;
use crate::app::{App, Msg};
use crate::panel::PanelTab;
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Look, Role};
use iced::widget::row;
use iced::{Element, Length};

const TABS: [(PanelTab, &str, icons::Icon); 6] = [
    (PanelTab::Session, "Session", icons::INFO),
    // The tab is narrow; the heading below it says "In this chat".
    (PanelTab::InChat, "This chat", icons::INVENTORY),
    (PanelTab::Accounts, "Accounts", icons::KEY),
    (PanelTab::Usage, "Usage", icons::CHART),
    (PanelTab::Skills, "Skills", icons::NAV_SKILLS),
    (PanelTab::Recordings, "Recordings", icons::REPLAY),
];

/// The panel with its tabs and active content.
pub(super) fn panel(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let title = match app.panel.tab {
        PanelTab::InChat => "In this chat",
        PanelTab::Timeline => "Timeline",
        shown => TABS
            .iter()
            .find(|(tab, ..)| *tab == shown)
            .map_or("Session panel", |(_, label, _)| label),
    };
    let header = row![
        ui::t(&look, Role::SectionTitle, title).width(Length::Fill),
        ui::icon_btn(
            &look,
            icons::CLOSE,
            "Close the panel",
            IconSize::Sm,
            false,
            Some(Msg::TogglePanel),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let tabs = ui::panel_tabs(
        &look,
        TABS.into_iter()
            .map(|(tab, label, icon)| ui::PanelTabItem {
                icon,
                label,
                selected: app.panel.tab == tab,
                count: String::new(),
                on_press: Msg::SelectTab(tab),
            })
            .collect(),
    );
    let body = match app.panel.tab {
        PanelTab::Accounts => accounts_body(app, p),
        PanelTab::Usage => usage_body(app, p),
        PanelTab::Skills => skills_body(app, p),
        PanelTab::Session => session_body(app, p),
        PanelTab::InChat => in_chat_body(app, p, ui::tokens::SIDE_PANEL),
        PanelTab::Recordings => recordings_body(app, p),
        PanelTab::Timeline => timeline_body(app, p),
    };
    ui::side_panel(&look, header.into(), tabs, body, None)
}
