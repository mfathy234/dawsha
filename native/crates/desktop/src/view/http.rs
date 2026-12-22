//! Draws the HTTP workspace, request editor, response and collection runner.

use super::http_environments::environment_page;
use super::http_runner_view::{mock_panel, runner_panel};
use super::http_support::{
    action, code_panel, console_panel, selected_request, shortcuts_panel, websocket_panel,
};
use super::http_tree::collection_rows;
use crate::app::http::{HttpMsg, HttpPage};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, row, Space};
use iced::{Element, Length};
use serde_json::Value;

/// Builds the HTTP workspace screen.
pub fn http_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.http;
    let look = Look::new(p);
    let mut sidebar = column![
        row![
            ui::tc(&look, Role::SectionTitle, Ink::Text, "Collections"),
            Space::new().width(Length::Fill),
            ui::icon_btn(
                &look,
                ui::icons::PLUS,
                "New collection",
                ui::IconSize::Sm,
                false,
                Some(Msg::Http(HttpMsg::AddCollection))
            ),
            ui::btn(&look, Kind::Default, "Import")
                .size(ui::Size::Sm)
                .on_press(Msg::Http(HttpMsg::ImportCurlFile))
        ]
        .align_y(iced::Alignment::Center)
        .spacing(ui::tokens::SP2)
        .wrap(),
        ui::field(&look, "Find requests", state.search.clone())
            .search()
            .compact()
            .on_input(|value| Msg::Http(HttpMsg::Search(value))),
    ]
    .spacing(ui::tokens::SP3);
    if state.collection_id.is_some() {
        sidebar = sidebar.push(
            row![action("+ Request", HttpMsg::AddRequest, &look),]
                .spacing(ui::tokens::SP1)
                .wrap(),
        );
    } else if state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        sidebar = sidebar.push(
            column![
                ui::empty_line(&look, "No collections yet. Make one to keep requests together, or import a cURL request."),
                row![
                    ui::btn(&look, Kind::Default, "New collection")
                        .on_press(Msg::Http(HttpMsg::AddCollection)),
                    ui::btn(&look, Kind::Default, "Import…")
                        .on_press(Msg::Http(HttpMsg::ImportCurlFile)),
                ]
                .spacing(ui::tokens::SP1)
                .wrap()
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    if let Some(workspace) = &state.workspace {
        if let Some(collections) = workspace.get("collections").and_then(Value::as_array) {
            for collection in collections {
                let id = collection
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let name = collection
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Collection");
                sidebar = sidebar.push(
                    ui::list_row(&look, name.to_owned())
                        .compact()
                        .selected(state.collection_id.as_deref() == Some(id))
                        .on_press(Msg::Http(HttpMsg::SelectCollection(id.to_owned()))),
                );
                if state.collection_id.as_deref() == Some(id) {
                    sidebar = sidebar.push(collection_rows(
                        collection,
                        &state.search,
                        state.request_id.as_deref(),
                        state.request_menu.as_deref(),
                        &look,
                    ));
                }
            }
        }
    }
    let navigation = column![
        nav_item(
            &look,
            "Collections",
            ui::icons::FOLDER,
            state.page == HttpPage::Collections,
            HttpPage::Collections
        ),
        nav_item(
            &look,
            "Environments",
            ui::icons::SETTINGS,
            state.page == HttpPage::Environments,
            HttpPage::Environments
        ),
        nav_item(
            &look,
            "History",
            ui::icons::HISTORY,
            state.page == HttpPage::History,
            HttpPage::History
        ),
        nav_item(
            &look,
            "Runner",
            ui::icons::PLAY,
            state.page == HttpPage::Runner,
            HttpPage::Runner
        ),
        nav_item(
            &look,
            "Mocks",
            ui::icons::INVENTORY,
            state.page == HttpPage::Mocks,
            HttpPage::Mocks
        ),
    ]
    .spacing(ui::tokens::SP2)
    .width(Length::Fixed(58.0));
    let side_body = row![navigation, sidebar.width(Length::Fixed(192.0))]
        .spacing(ui::tokens::SP1)
        .height(Length::Fill);
    let collections = ui::sidebar(
        &look,
        Space::new().height(Length::Fixed(0.0)).into(),
        side_body.into(),
        Space::new().height(Length::Fixed(0.0)).into(),
    );
    let side = collections;
    let main: Element<'_, Msg> = match state.page {
        HttpPage::Collections => workspace_page(state, look),
        HttpPage::Environments => environment_page(state, &look).into(),
        HttpPage::History => super::http_history::history_page(state, &look),
        HttpPage::Runner => runner_panel(state, &look),
        HttpPage::Mocks => mock_panel(state, &look),
    };
    let main_area = if state.page == HttpPage::Collections {
        main
    } else {
        ui::scroll(&look, main)
    };
    let code_drawer: Element<'_, Msg> = if state.code_open {
        code_panel(state, &look)
    } else {
        Space::new().width(Length::Fixed(0.0)).into()
    };
    let content = row![side, main_area, code_drawer]
        .spacing(ui::tokens::SP1)
        .height(Length::Fill);
    let workspace_name = app
        .settings
        .folder
        .as_deref()
        .map(std::path::Path::new)
        .and_then(std::path::Path::file_name)
        .and_then(std::ffi::OsStr::to_str)
        .map_or_else(
            || "Personal workspace".to_owned(),
            |name| format!("{name} workspace"),
        );
    let mut footer = column![row![
        ui::btn(&look, Kind::Ghost, "Console").on_press(Msg::Http(HttpMsg::ToggleConsole)),
        ui::btn(&look, Kind::Ghost, "Runner")
            .on_press(Msg::Http(HttpMsg::Navigate(HttpPage::Runner))),
        ui::btn(
            &look,
            Kind::Ghost,
            if state.mock_server.is_some() {
                "Mock: on"
            } else {
                "Mock: off"
            }
        )
        .on_press(Msg::Http(HttpMsg::Navigate(HttpPage::Mocks))),
        Space::new().width(Length::Fill),
        ui::btn(&look, Kind::Ghost, format!("{workspace_name}  ▾"))
            .on_press(Msg::Http(HttpMsg::ToggleWorkspacePicker)),
        ui::btn(&look, Kind::Ghost, "Shortcuts").on_press(Msg::Http(HttpMsg::ToggleShortcuts)),
    ]
    .spacing(ui::tokens::SP2)
    .wrap()]
    .spacing(ui::tokens::SP1);
    if state.workspace_picker_open {
        footer = footer.push(
            row![ui::btn(&look, Kind::Default, "Personal workspace")
                .on_press(Msg::Http(HttpMsg::SwitchWorkspace(None))),]
            .spacing(ui::tokens::SP1)
            .wrap(),
        );
        for folder in &app.settings.recent_folders {
            let label = std::path::Path::new(folder)
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .unwrap_or(folder)
                .to_owned();
            footer = footer.push(
                ui::btn(&look, Kind::Default, label)
                    .on_press(Msg::Http(HttpMsg::SwitchWorkspace(Some(folder.clone())))),
            );
        }
    }
    let mut content = column![content];
    if state.console_open {
        content = content
            .push(ui::card::seam(&look))
            .push(console_panel(state, &look));
    }
    if state.shortcuts_open {
        content = content
            .push(ui::card::seam(&look))
            .push(shortcuts_panel(&look));
    }
    content = content.push(ui::card::seam(&look)).push(footer);
    let content = content.spacing(ui::tokens::SP1).height(Length::Fill);
    if let Some((_, preview)) = &state.delete_request {
        let name = selected_request(state)
            .and_then(|request| request.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("Request");
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "request",
                name,
                &format!(
                    "This will delete {name} and {} stored item(s).",
                    preview.len()
                ),
                Msg::Http(HttpMsg::ConfirmDelete),
                Msg::Http(HttpMsg::CancelDelete),
            ),
            Msg::Http(HttpMsg::CancelDelete),
        );
    }
    if state.confirm_clear_cookies {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Clear,
                "cookie jar",
                "all cookies",
                "This removes all saved cookies.",
                Msg::Http(HttpMsg::ConfirmClearCookies),
                Msg::Http(HttpMsg::CancelClearCookies),
            ),
            Msg::Http(HttpMsg::CancelClearCookies),
        );
    }
    if let Some((_, name)) = &state.delete_collection {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "collection",
                name,
                "This deletes the collection and its requests.",
                Msg::Http(HttpMsg::ConfirmDeleteCollection),
                Msg::Http(HttpMsg::CancelDeleteCollection),
            ),
            Msg::Http(HttpMsg::CancelDeleteCollection),
        );
    }
    if let Some((_, name)) = &state.delete_environment {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "environment",
                name,
                "This removes the environment and its variables.",
                Msg::Http(HttpMsg::ConfirmDeleteEnvironment),
                Msg::Http(HttpMsg::CancelDeleteEnvironment),
            ),
            Msg::Http(HttpMsg::CancelDeleteEnvironment),
        );
    }
    content.into()
}

fn nav_item(
    look: &Look,
    label: &'static str,
    icon: ui::icons::Icon,
    selected: bool,
    page: HttpPage,
) -> Element<'static, Msg> {
    let name: Element<'static, Msg> = if selected {
        ui::tc(look, Role::Caption, Ink::Text, label).into()
    } else {
        Space::new().width(Length::Fixed(0.0)).into()
    };
    column![
        ui::icon_btn(
            look,
            icon,
            label,
            ui::IconSize::Md,
            selected,
            Some(Msg::Http(HttpMsg::Navigate(page))),
        ),
        name,
    ]
    .spacing(ui::tokens::SP1)
    .align_x(iced::Alignment::Center)
    .width(Length::Fill)
    .into()
}

fn workspace_page<'a>(state: &'a crate::app::http::HttpState, look: Look) -> Element<'a, Msg> {
    if state.loading {
        return ui::page_fixed(ui::loading(&look, "Loading HTTP workspace…"));
    }
    if state.workspace.is_none() {
        return ui::page_fixed(ui::empty(
            &look,
            "HTTP workspace",
            "The HTTP workspace has no loaded data yet.",
            vec![ui::btn(&look, Kind::Primary, "Load workspace")
                .on_press(Msg::Http(HttpMsg::Load))
                .into()],
        ));
    }
    if selected_request(state).is_none() && !state.request_is_new {
        let empty = if state.collection_id.is_some() {
            ui::empty(
                &look,
                "New request",
                "Choose a request or add one to this collection.",
                vec![ui::btn(&look, Kind::Primary, "New request")
                    .on_press(Msg::Http(HttpMsg::AddRequest))
                    .into()],
            )
        } else {
            ui::empty_line(&look, "Select a collection to browse its requests.")
        };
        return ui::page_fixed(empty);
    };

    if state.request_kind == "websocket" {
        return ui::page_fixed(
            column![
                super::http_request::request_area(state, &look),
                websocket_panel(state, &look),
            ]
            .spacing(ui::tokens::SP3)
            .height(Length::Fill),
        );
    }

    let request_editor = column![super::http_request_sections::request_section(state, &look),]
        .spacing(ui::tokens::SP2);
    let response = super::http_response::response_panel(state, &look);
    let split: Element<'a, Msg> = match state.layout {
        crate::app::http::HttpLayout::Side | crate::app::http::HttpLayout::Code => row![
            ui::card(&look, ui::scroll(&look, request_editor)).width(Length::FillPortion(1)),
            ui::card::seam_v(&look),
            ui::card(&look, ui::scroll(&look, response)).width(Length::FillPortion(1)),
        ]
        .spacing(ui::tokens::SP3)
        .height(Length::Fill)
        .into(),
        crate::app::http::HttpLayout::Stack => column![
            ui::card(&look, ui::scroll(&look, request_editor)).height(Length::FillPortion(1)),
            ui::card::seam(&look),
            ui::card(&look, ui::scroll(&look, response)).height(Length::FillPortion(1)),
        ]
        .spacing(ui::tokens::SP3)
        .height(Length::Fill)
        .into(),
    };
    ui::page_fixed(
        column![super::http_request::request_area(state, &look), split,]
            .spacing(ui::tokens::SP3)
            .height(Length::Fill),
    )
}
