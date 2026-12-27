//! The section tabs and the collections column of the HTTP workspace.

use crate::app::http::projects::ProjectsMsg;
use crate::app::http::{HttpMenu, HttpMsg, HttpPage, HttpState};
use crate::app::{App, Msg};
use crate::ui::{self, http_buttons, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

/// The five section tabs; only the open one says its name.
pub(super) fn section_tabs<'a>(state: &HttpState, look: &Look, width: f32) -> Element<'a, Msg> {
    let pages = [
        (HttpPage::Collections, ui::icons::FOLDER, "Collections"),
        (HttpPage::Environments, ui::icons::ENV, "Envs"),
        (HttpPage::History, ui::icons::HISTORY, "History"),
        (HttpPage::Runner, ui::icons::PLAY, "Runner"),
        (HttpPage::Mocks, ui::icons::SERVER, "Mocks"),
    ];
    let mut tabs = row![].spacing(ui::tokens::SP_H);
    for (page, icon, name) in pages {
        let selected = state.page == page;
        let tab = http_kit::pill_tab(
            look,
            Some(icon),
            // The open page's name only where all five tabs still fit beside it.
            (selected && width >= ui::text_width(name, Role::Body, None) + 188.0)
                .then(|| name.to_owned()),
            None,
            selected,
            Msg::Http(HttpMsg::Navigate(page)),
        );
        tabs = tabs.push(ui::tip_on(look, tab, name));
    }
    container(tabs)
        .padding(Padding {
            top: ui::tokens::SP2,
            right: ui::tokens::SP2,
            bottom: ui::tokens::SP_H,
            left: ui::tokens::SP2,
        })
        .into()
}

/// The column gives way down to 200 px when the page beside it is short of room.
pub(super) fn column_width(app: &App) -> f32 {
    let drawer = if app.http.code_open && !drawer_over(app) {
        super::http_drawers::drawer_width(app)
    } else {
        0.0
    };
    (app.window.width - app.sidebar_width() - drawer - 480.0).clamp(200.0, ui::tokens::SIDEBAR)
}

/// Whether the code drawer has to cover the page: beside it, the request would have no room.
pub(super) fn drawer_over(app: &App) -> bool {
    let room = app.window.width - app.sidebar_width();
    let column = (room - 480.0).clamp(200.0, ui::tokens::SIDEBAR);
    room - column - super::http_drawers::drawer_width(app) < 420.0
}

/// The collections column: tabs, search, tree and the workspace it belongs to.
pub(super) fn side_column<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.http;
    let head = row![
        ui::line(look, Role::Label, Ink::Text, "Collections"),
        Space::new().width(Length::Fill),
        ui::icon_btn(
            look,
            ui::icons::PLUS,
            "New collection",
            ui::IconSize::Sm,
            false,
            Some(Msg::Http(HttpMsg::AddCollection)),
        ),
        import_menu(state, look),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Vertical::Center);
    let search = ui::field(look, "Find requests", state.search.clone())
        .search()
        .compact()
        .id(crate::app::http::tree_ops::search_id())
        .on_input(|value| Msg::Http(HttpMsg::Search(value)));
    let content = column![
        section_tabs(state, look, column_width(app)),
        container(head).padding(Padding {
            top: ui::tokens::SP2,
            right: ui::tokens::SP2,
            bottom: ui::tokens::SP1,
            left: ui::tokens::SP3,
        }),
        container(search).padding(Padding {
            top: 0.0,
            right: ui::tokens::SP2,
            bottom: ui::tokens::SP2,
            left: ui::tokens::SP2,
        }),
        ui::scroll(
            look,
            container(match &state.all_projects {
                Some(all) => super::http_projects::tree(all, &state.search, look),
                None => super::http_tree::tree(state, look),
            })
            .padding(Padding {
                top: 0.0,
                right: ui::tokens::SP2,
                bottom: ui::tokens::SP2,
                left: ui::tokens::SP2,
            })
        ),
        ui::card::seam(look),
        workspace_picker(app, look),
    ];
    http_kit::fill(look.p.chrome, 0.0, content)
        .width(Length::Fixed(column_width(app)))
        .height(Length::Fill)
        .into()
}

/// Dawsha 1's "Import" menu: the formats, then an export per collection.
pub(super) fn import_menu<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let open = state.menu == Some(HttpMenu::Import);
    let popup = open.then(|| {
        let item = |label: String, message: HttpMsg| {
            ui::menu_item(
                look,
                ui::Lead::None,
                label,
                None,
                false,
                Some(Msg::Http(message)),
            )
        };
        let formats = [
            (
                "Postman collection (v2.0 / v2.1 JSON)",
                "postman-collection",
            ),
            ("Postman environment / globals", "postman-environment"),
            ("Postman data dump (everything)", "postman-dump"),
            ("cURL command", "curl"),
            ("OpenAPI 3 / Swagger 2", "openapi"),
            (".http / .rest files (VS Code REST Client)", "dothttp"),
            ("Insomnia export", "insomnia"),
            ("Bruno export", "bruno"),
            ("HAR file (from the browser)", "har"),
        ];
        let mut items = vec![ui::menu_group(look, "Import into .dawsha/http")];
        items.extend(formats.into_iter().map(|(label, format)| {
            let message = if format == "curl" {
                HttpMsg::CurlPrompt(Some(String::new()))
            } else {
                HttpMsg::ImportFile(format)
            };
            item(label.to_owned(), message)
        }));
        let collections = state
            .workspace
            .as_ref()
            .and_then(|workspace| workspace["collections"].as_array());
        let mut first = true;
        for collection in collections.into_iter().flatten() {
            let Some(id) = collection["id"].as_str() else {
                continue;
            };
            if std::mem::take(&mut first) {
                items.push(ui::menu_separator(look));
            }
            let name = ui::dialog::shorten(collection["name"].as_str().unwrap_or(""), 18);
            items.push(item(
                format!("Export {name} as Postman collection…"),
                HttpMsg::ExportCollection(id.to_owned()),
            ));
        }
        ui::menu(look, 360.0, items)
    });
    let anchor = ui::btn(look, Kind::Ghost, "Import")
        .size(Size::Sm)
        .on_press(Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::Import))));
    ui::hung_menu(anchor, popup, Msg::Http(HttpMsg::ToggleMenu(None)))
}

fn folder_name(folder: &str) -> String {
    std::path::Path::new(folder)
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or(folder)
        .to_owned()
}

fn workspace_picker<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let current = app.settings.folder.as_deref();
    let name = current.map_or_else(|| "Personal".to_owned(), folder_name);
    let open = app.http.menu == Some(HttpMenu::Workspace);
    let state_shows_all = app.http.all_projects.is_some();
    let popup = open.then(|| {
        let mut items = vec![ui::menu_item(
            look,
            ui::Lead::None,
            "Personal workspace",
            None,
            current.is_none(),
            Some(Msg::Http(HttpMsg::SwitchWorkspace(None))),
        )];
        for folder in &app.settings.project_folders() {
            items.push(ui::menu_item(
                look,
                ui::Lead::None,
                crate::cli::project_name(app, folder),
                None,
                current == Some(folder.as_str()),
                Some(Msg::Http(HttpMsg::SwitchWorkspace(Some(folder.clone())))),
            ));
        }
        items.push(ui::menu_separator(look));
        items.push(ui::menu_item(
            look,
            ui::Lead::None,
            "All projects",
            None,
            state_shows_all,
            Some(Msg::Http(HttpMsg::Projects(ProjectsMsg::Show(true)))),
        ));
        ui::dropdown_panel(look, 240.0, items)
    });
    let anchor = http_buttons::quiet(
        look,
        Some(ui::icons::FOLDER),
        ui::fit_text(&name, 18),
        None,
        open,
        Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::Workspace))),
    );
    let note = if current.is_some() {
        ".dawsha/http · in git"
    } else {
        "this machine only"
    };
    container(
        row![
            ui::hung_menu(anchor, popup, Msg::Http(HttpMsg::ToggleMenu(None))),
            Space::new().width(Length::Fill),
            ui::line(look, Role::Caption, Ink::Text3, note),
        ]
        .align_y(Vertical::Center),
    )
    .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2]))
    .into()
}

/// The name of the workspace and how many environments it has, for the status bar.
pub(super) fn workspace_summary(app: &App) -> String {
    let kind = if app.settings.folder.is_some() {
        "Project"
    } else {
        "Personal"
    };
    let count = app
        .http
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("environments"))
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let plural = if count == 1 { "" } else { "s" };
    format!("{kind} workspace · {count} environment{plural}")
}
