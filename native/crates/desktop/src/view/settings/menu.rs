//! The section menu: its title, the search and the sections in groups that fold.

use super::search;
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg, SettingsSection};
use crate::ui::{self, icons, Ink, Look, Role};
use iced::widget::{column, container};
use iced::{Element, Length, Padding};

pub(super) const WIDTH: f32 = ui::tokens::SIDEBAR;

/// The menu's scroll area.
pub fn menu_id() -> iced::widget::Id {
    iced::widget::Id::new(MENU)
}

/// The open section's entry.
pub fn open_tab_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-menu-open")
}

const MENU: &str = "settings-menu";

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

fn icon(section: SettingsSection) -> icons::Icon {
    use SettingsSection as S;
    match section {
        S::General => icons::SETTINGS,
        S::Appearance => icons::PALETTE,
        S::Shortcuts => icons::BOLT,
        S::Notifications => icons::BELL,
        S::Sessions => icons::LAYOUT,
        S::Terminal => icons::TERMINAL,
        S::History => icons::HISTORY,
        S::Agents => icons::TOOL_AGENT,
        S::AgentStatus => icons::EYE,
        S::Accounts => icons::PERSON,
        S::Mcp => icons::PLUG,
        S::ClaudeFeatures => icons::NAV_SKILLS,
        S::Instructions => icons::FILE,
        S::ProjectSetup => icons::FOLDER,
        S::ConnectedAccounts => icons::LINK,
        S::Http => icons::NAV_HTTP,
        S::RemoteAccess => icons::PHONE,
        S::Import => icons::DOWNLOAD,
        S::Updates => icons::REFRESH,
        S::About => icons::INFO,
    }
}

pub(super) fn menu<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let screen = &app.settings_screen;
    let query = screen.query.clone();
    let searching = !query.trim().is_empty();
    // Escape clears the search, and is a dialog's when one is in front.
    let clears = !query.is_empty() && !app.dialog_open();
    let search_field = ui::on_escape_maybe(
        ui::field(look, "Find in Settings", query.clone())
            .search()
            .height(ui::tokens::H_LG)
            .on_input(|text| send(SettingsMsg::Search(text)))
            .on_submit(send(SettingsMsg::FindFirst)),
        clears.then(|| send(SettingsMsg::Search(String::new()))),
    );
    let found = search::sections(&query);
    let mut groups = column![].spacing(ui::tokens::SP3);
    if found.is_empty() {
        groups = groups.push(
            container(ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                "No matching settings",
            ))
            .padding(ui::tokens::SP3),
        );
    }
    for (label, sections) in SettingsSection::GROUPS {
        let mut tabs = column![].spacing(ui::tokens::SP_H);
        let mut any = false;
        for section in sections.iter().filter(|section| found.contains(section)) {
            any = true;
            let chosen = *section == app.settings_section;
            let tab = ui::menu_tab(
                look,
                icon(*section),
                search::name(*section),
                chosen,
                Msg::SettingsSectionChanged(*section),
            );
            tabs = tabs.push(if chosen {
                container(tab).id(open_tab_id()).into()
            } else {
                tab
            });
        }
        if !any {
            continue;
        }
        // A search shows what it found, whatever is folded.
        let open = searching || !screen.folded.contains(&label);
        let since = screen
            .fold_since
            .filter(|(group, since)| {
                !searching && *group == label && ui::motion::moving(*since, ui::motion::FOLD)
            })
            .map(|(_, since)| since);
        let mut group = column![ui::fold_header(
            look,
            label,
            open,
            (!searching).then(|| send(SettingsMsg::Fold(label)))
        )]
        .spacing(ui::tokens::SP_H);
        if open || since.is_some() {
            group = group.push(ui::fold::fold(tabs, None, since, open));
        }
        groups = groups.push(group);
    }
    let back = ui::btn(look, ui::Kind::Ghost, "Back to sessions")
        .icon(icons::ARROW_LEFT)
        .fill_start()
        .on_press(Msg::ToggleSettings);
    let top = container(column![back, search_field].spacing(ui::tokens::SP2))
        .padding(Padding::from(ui::tokens::SP3));
    let list = container(groups).padding(Padding {
        top: 0.0,
        right: ui::tokens::SP3,
        bottom: ui::tokens::SP4,
        left: ui::tokens::SP3,
    });
    let content = column![top, ui::named_scroll(look, MENU, list)].height(Length::Fill);
    ui::frame::column_surface(look, WIDTH, content)
}
