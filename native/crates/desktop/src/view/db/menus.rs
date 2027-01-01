//! The menus of the screen, each placed next to the control that opens it.

use super::{db, BAR, TABS};
use crate::app::db::{DbMenu, DbMsg, COPY_FORMATS};
use crate::app::{App, Msg};
use crate::ui::overlay::{drop_down, Place};
use crate::ui::{self, icons, IconSize, Lead, Look};
use iced::widget::{column, container, stack};
use iced::{Element, Length};

const WIDTH: f32 = 300.0;

/// Where each menu of the Databases page opens, beside the `side` wide table list.
pub(super) fn page_place(app: &App, side: f32) -> impl Fn(DbMenu) -> Place {
    let catalogs = app.db.database_catalogs.len() > 1;
    move |menu| {
        let below_bar = TABS + BAR;
        let left = |top: f32, left: f32| Place::Left { top, left };
        match menu {
            DbMenu::Connections => left(44.0, 8.0),
            DbMenu::Database => left(84.0, 8.0),
            DbMenu::Schema => left(if catalogs { 124.0 } else { 84.0 }, 8.0),
            DbMenu::Saved => left(below_bar, side + 176.0),
            DbMenu::History => left(below_bar, side + 256.0),
            DbMenu::Agent => Place::Right {
                top: ui::tokens::SP1,
                right: ui::tokens::SP3,
            },
            DbMenu::Export
            | DbMenu::Tables
            | DbMenu::Pane
            | DbMenu::PaneMove
            | DbMenu::Pick
            | DbMenu::Put => Place::Right {
                top: below_bar,
                right: ui::tokens::SP3,
            },
        }
    }
}

/// `base` with the open menu over it, where `place` puts it in the area `base` is drawn in.
pub(super) fn layer<'a>(
    look: &Look,
    app: &'a App,
    base: Element<'a, Msg>,
    place: impl Fn(DbMenu) -> Place,
) -> Element<'a, Msg> {
    let Some(menu) = app.db.menu else {
        // Always the same shape, so scroll positions under it survive a menu opening.
        return stack![base].into();
    };
    let (items, width) = match menu {
        DbMenu::Connections => (connections(look, app), WIDTH),
        DbMenu::Database => (databases(look, app), WIDTH),
        DbMenu::Schema => (schemas(look, app), 240.0),
        DbMenu::Saved => (saved(look, app), WIDTH),
        DbMenu::History => (history(look, app), 380.0),
        DbMenu::Agent => (agents(look, app), WIDTH),
        DbMenu::Export => (export(look), 240.0),
        DbMenu::Tables => (super::beside_menus::tables(look, app), 280.0),
        DbMenu::Pane => (super::beside_menus::pane(look, app), 240.0),
        DbMenu::PaneMove => (super::beside_menus::sides(look, app), 240.0),
        // The pane's header draws this one, over the window.
        DbMenu::Pick => return stack![base].into(),
        DbMenu::Put => (super::beside_menus::sessions(look, app), 260.0),
    };
    let list = column(items).spacing(1);
    let content: Element<'a, Msg> = container(ui::scroll(look, list))
        .height(Length::Shrink)
        .max_height(360.0)
        .into();
    drop_down(
        base,
        ui::menu(look, width, vec![content]),
        place(menu),
        db(DbMsg::Menu(None)),
    )
}

/// The open sessions, then a new one of each agent.
fn agents<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    let open = crate::app::db::ask_sessions(app);
    let title = if open.is_empty() {
        "No session is open"
    } else {
        "Send to session"
    };
    let mut items = vec![ui::menu_group(look, title)];
    for index in &open {
        let name = app.panes[*index].name.as_str();
        items.push(item(look, name, false, DbMsg::AskSession(*index)));
    }
    if !open.is_empty() {
        items.push(ui::menu_separator(look));
    }
    for (index, (kind, _, _)) in crate::app::LAUNCHERS.iter().enumerate() {
        if kind.agent().is_some() {
            let label = format!("New {} session", crate::app::short_name(*kind));
            items.push(item(look, &label, false, DbMsg::AskNew(index)));
        }
    }
    items
}

pub(super) fn engine_name(engine: &str) -> &'static str {
    match engine {
        "postgres" => "PostgreSQL",
        "mysql" => "MySQL",
        "sqlserver" => "SQL Server",
        "mongodb" => "MongoDB",
        "redis" => "Redis",
        _ => "SQLite",
    }
}

/// "SQLite   ·   C:\data\sales.db".
pub(super) fn connection_detail(value: &serde_json::Value) -> String {
    let text = |key: &str| value[key].as_str().unwrap_or_default();
    let engine = text("engine");
    let address = if engine == "sqlite" {
        text("file")
            .strip_prefix(r"\\?\")
            .unwrap_or(text("file"))
            .to_owned()
    } else if value["mode"].as_str() == Some("string") {
        "connection string".to_owned()
    } else {
        match value["port"].as_u64() {
            Some(port) if port > 0 => format!("{}:{port}", text("host")),
            _ => text("host").to_owned(),
        }
    };
    format!("{}   ·   {address}", engine_name(engine))
}

pub(super) fn item<'a>(
    look: &Look,
    label: &str,
    checked: bool,
    message: DbMsg,
) -> Element<'a, Msg> {
    ui::menu_item(look, Lead::None, label, None, checked, Some(db(message)))
}

fn connections<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    let mut items = vec![ui::menu_group(look, "Connections")];
    for value in &app.db.connections {
        let id = value["id"].as_str().unwrap_or_default().to_owned();
        let name = value["name"].as_str().unwrap_or("Connection");
        let current = id == app.db.selected;
        items.push(
            ui::list_row(look, name)
                .light()
                .lead(Lead::Icon(if current {
                    icons::CHECK
                } else {
                    icons::DATABASE
                }))
                .secondary(ui::fit_text(&connection_detail(value), 29))
                .selected(current)
                .trailing(ui::icon_btn(
                    look,
                    icons::TOOL_EDIT,
                    "Edit connection",
                    IconSize::Sm,
                    false,
                    Some(db(DbMsg::EditConnection(id.clone()))),
                ))
                .trailing(ui::icon_btn(
                    look,
                    icons::TRASH,
                    "Remove connection",
                    IconSize::Sm,
                    false,
                    Some(db(DbMsg::AskRemove(id.clone()))),
                ))
                .on_press(db(DbMsg::SwitchConnection(id)))
                .into(),
        );
    }
    if !app.db.selected.is_empty() && !app.db.read_only() {
        items.push(ui::menu_separator(look));
        items.push(ui::menu_group(look, "Database"));
        items.push(ui::menu_item(
            look,
            Lead::Icon(icons::LOCK),
            "Read only",
            None,
            true,
            Some(db(DbMsg::ReadOnly(true))),
        ));
    }
    items.push(ui::menu_separator(look));
    for (icon, label, message) in [
        (icons::PLUS, "New connection", DbMsg::OpenForm),
        (icons::SEARCH, "Discover local databases", DbMsg::Discover),
    ] {
        items.push(ui::menu_item(
            look,
            Lead::Icon(icon),
            label,
            None,
            false,
            Some(db(message)),
        ));
    }
    items
}

fn databases<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    app.db
        .database_catalogs
        .iter()
        .map(|name| {
            let checked = *name == app.db.selected_database;
            item(look, name, checked, DbMsg::SelectDatabase(name.clone()))
        })
        .collect()
}

fn schemas<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    app.db
        .schemas
        .iter()
        .map(|name| {
            let checked = *name == app.db.schema;
            item(look, name, checked, DbMsg::SelectSchema(name.clone()))
        })
        .collect()
}

fn saved<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    let name = app.db.connection_text("name");
    let mut items = vec![
        ui::menu_item(
            look,
            Lead::Icon(icons::PLUS),
            "Save this query…",
            None,
            false,
            Some(db(DbMsg::AskSave)),
        ),
        ui::menu_separator(look),
    ];
    if let Some(error) = &app.db.saved_error {
        items.push(ui::empty_line(look, error.clone()));
    } else if app.db.saved.is_empty() {
        items.push(ui::empty_line(
            look,
            format!("Queries you save on {name} appear here."),
        ));
    }
    for query in &app.db.saved {
        items.push(
            ui::list_row(look, query.name.clone())
                .light()
                .lead(Lead::Icon(icons::FILE))
                .trailing(ui::icon_btn(
                    look,
                    icons::TRASH,
                    "Delete saved query",
                    IconSize::Sm,
                    false,
                    Some(db(DbMsg::AskDeleteSaved(query.id.clone()))),
                ))
                .on_press(db(DbMsg::UseSaved(query.id.clone())))
                .into(),
        );
    }
    items
}

fn history<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    let name = app.db.connection_text("name");
    if let Some(error) = &app.db.history_error {
        return vec![ui::empty_line(look, error.clone())];
    }
    if app.db.history.is_empty() {
        return vec![ui::empty_line(
            look,
            format!("Statements you run on {name} appear here."),
        )];
    }
    let mut items: Vec<Element<'a, Msg>> = app
        .db
        .history
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let line = entry.sql.split_whitespace().collect::<Vec<_>>().join(" ");
            let outcome = if entry.error.is_some() {
                "Failed".to_owned()
            } else {
                format!("{} rows · {} ms", entry.rows, entry.ms)
            };
            ui::list_row(look, ui::fit_text(&line, 80))
                .light()
                .secondary(outcome)
                .on_press(db(DbMsg::UseHistory(index)))
                .into()
        })
        .collect();
    items.push(ui::menu_separator(look));
    items.push(item(
        look,
        &format!("Clear history of {name}"),
        false,
        DbMsg::AskClearHistory,
    ));
    items
}

fn export<'a>(look: &Look) -> Vec<Element<'a, Msg>> {
    let mut items = vec![ui::menu_group(look, "Copy the rows shown")];
    for (format, label) in COPY_FORMATS {
        items.push(item(look, label, false, DbMsg::Export(format, false)));
    }
    items.push(ui::menu_separator(look));
    items.push(ui::menu_group(look, "Save to a file"));
    for (format, label) in COPY_FORMATS {
        items.push(item(
            look,
            &format!("{label}…"),
            false,
            DbMsg::Export(format, true),
        ));
    }
    items
}
