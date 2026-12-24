//! The section menu: the way back, "Find in Settings" and the sections.

use super::search;
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container};
use iced::{Element, Length};

const MENU_WIDTH: f32 = 220.0;

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

pub(super) fn menu<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let back = ui::btn(look, Kind::Ghost, "\u{2190}  Back to sessions")
        .fill_start()
        .on_press(Msg::ToggleSettings);
    let query = app.settings_screen.query.clone();
    // Escape clears the search, and is a dialog's when one is in front.
    let clears = !query.is_empty() && !app.dialog_open();
    let search_field = ui::on_escape_maybe(
        ui::field(look, "Find in Settings", query.clone())
            .height(ui::tokens::H_LG)
            .on_input(|text| send(SettingsMsg::Search(text))),
        clears.then(|| send(SettingsMsg::Search(String::new()))),
    );
    let found = search::sections(&query);
    let mut tabs = column![].spacing(ui::tokens::SP1);
    if found.is_empty() {
        tabs = tabs.push(
            container(ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                "No matching settings sections",
            ))
            .padding(ui::tokens::SP2),
        );
    }
    for section in found {
        tabs = tabs.push(ui::menu_tab(
            look,
            search::name(section),
            section == app.settings_section,
            Msg::SettingsSectionChanged(section),
        ));
    }
    container(column![back, search_field, ui::scroll(look, tabs)].spacing(ui::tokens::SP2))
        .width(Length::Fixed(MENU_WIDTH))
        .height(Length::Fill)
        .padding(ui::tokens::SP3)
        .into()
}
