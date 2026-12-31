//! The menus of the pane beside the terminals: its table picker, its own menu, its side and the sessions that can
//! take rows.

use super::db;
use super::menus::item;
use crate::app::db::{BesideMsg, DbMenu, DbMsg, DocKind, GridMsg, PaneTarget};
use crate::app::{App, Msg};
use crate::ui::{self, icons, Lead, Look};
use iced::Element;

fn beside(message: BesideMsg) -> DbMsg {
    DbMsg::Beside(message)
}

fn entry<'a>(look: &Look, icon: icons::Icon, label: &str, message: DbMsg) -> Element<'a, Msg> {
    ui::menu_item(
        look,
        Lead::Icon(icon),
        label,
        None,
        false,
        Some(db(message)),
    )
}

/// The tables with a filter, and the open queries.
pub(super) fn tables<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    let state = &app.db;
    let mut items = Vec::new();
    items.push(
        ui::field(
            look,
            if state.engine() == "redis" {
                "Filter keys, such as session:*"
            } else {
                "Filter tables"
            },
            state.filter.as_str(),
        )
        .search()
        .compact()
        .on_input(|value| db(DbMsg::Filter(value)))
        .into(),
    );
    let shown = state.active_doc().and_then(|doc| match &doc.kind {
        DocKind::Table { schema, table } if *schema == state.schema => Some(table.as_str()),
        _ => None,
    });
    let redis = state.engine() == "redis";
    if state.tables.is_empty() {
        let words = if state.exploring {
            "Loading…"
        } else if state.filter.is_empty() && redis {
            "No keys found."
        } else if state.filter.is_empty() {
            "No tables found."
        } else if redis {
            "No keys match this filter."
        } else {
            "No tables match this filter."
        };
        items.push(ui::empty_line(look, words));
    }
    if redis {
        for (prefix, count) in super::explorer::prefixes(&state.tables) {
            items.push(
                ui::list_row(look, format!("{prefix}:"))
                    .light()
                    .compact()
                    .lead(Lead::Icon(icons::FOLDER))
                    .meta(count.to_string())
                    .on_press(db(DbMsg::Filter(format!("{prefix}:*"))))
                    .into(),
            );
        }
    }
    for table in &state.tables {
        let show = beside(BesideMsg::Show(PaneTarget::Table(table.name.clone())));
        if redis {
            items.push(
                ui::list_row(look, ui::fit_text(&table.name, 30))
                    .light()
                    .compact()
                    .lead(Lead::Icon(icons::KEY))
                    .meta(table.kind.clone())
                    .selected(shown == Some(table.name.as_str()))
                    .on_press(db(show))
                    .into(),
            );
        } else {
            items.push(ui::menu_item(
                look,
                Lead::Icon(icons::TABLE),
                ui::fit_text(&table.name, 30),
                None,
                shown == Some(table.name.as_str()),
                Some(db(show)),
            ));
        }
    }
    if state.explorer_more && !state.tables.is_empty() {
        items.push(
            ui::tc(
                look,
                crate::ui::Role::Caption,
                crate::ui::Ink::Text3,
                format!(
                    "Showing the first {} keys. Type in the filter to narrow the list.",
                    state.tables.len()
                ),
            )
            .into(),
        );
    }
    let queries: Vec<_> = state
        .docs
        .iter()
        .filter(|doc| matches!(doc.kind, DocKind::Query { .. }))
        .collect();
    if state.engine() == "mongodb" && queries.is_empty() {
        return items;
    }
    items.push(ui::menu_separator(look));
    items.push(ui::menu_group(look, "Queries"));
    for doc in queries {
        items.push(ui::menu_item(
            look,
            Lead::Icon(icons::TERMINAL),
            doc.title(state.engine()),
            None,
            state.active == Some(doc.id),
            Some(db(beside(BesideMsg::Show(PaneTarget::Doc(doc.id))))),
        ));
    }
    if state.engine() != "mongodb" {
        items.push(entry(
            look,
            icons::PLUS,
            "New query",
            beside(BesideMsg::Show(PaneTarget::NewQuery)),
        ));
    }
    items
}

/// The pane's own menu.
pub(super) fn pane<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    let large = app.db_beside.as_ref().is_some_and(|pane| pane.large);
    let mut items = vec![
        ui::menu_group(look, "Pane"),
        entry(
            look,
            icons::LAYOUT,
            "Move pane…",
            DbMsg::Menu(Some(DbMenu::PaneMove)),
        ),
    ];
    if !app.panes.is_empty() {
        let (icon, label) = if large {
            (icons::RESTORE, "Make small again")
        } else {
            (icons::MAXIMIZE, "Make large")
        };
        items.push(entry(look, icon, label, beside(BesideMsg::Large)));
    }
    items.push(ui::menu_group(look, "Database"));
    if !app.db.selected.is_empty() && !app.db.read_only() {
        items.push(ui::menu_item(
            look,
            Lead::Icon(icons::LOCK),
            "Read only",
            None,
            true,
            Some(db(DbMsg::ReadOnly(true))),
        ));
    }
    if app.db.active_doc().is_some() {
        items.push(entry(
            look,
            icons::REFRESH,
            "Reload rows",
            beside(BesideMsg::Refresh),
        ));
    }
    items.push(entry(
        look,
        icons::DATABASE,
        "Open on the Databases page",
        beside(BesideMsg::Page),
    ));
    items.push(ui::menu_separator(look));
    items.push(entry(
        look,
        icons::CLOSE,
        "Close pane",
        beside(BesideMsg::Close),
    ));
    items
}

/// Left or right of the terminals.
pub(super) fn sides<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    let left = app.db_beside.as_ref().is_some_and(|pane| pane.left);
    vec![
        ui::menu_group(look, "Move pane"),
        item(
            look,
            "Left of the terminals",
            left,
            beside(BesideMsg::Side(true)),
        ),
        item(
            look,
            "Right of the terminals",
            !left,
            beside(BesideMsg::Side(false)),
        ),
    ]
}

/// The agent sessions that can take the rows.
pub(super) fn sessions<'a>(look: &Look, app: &'a App) -> Vec<Element<'a, Msg>> {
    let mut items = vec![ui::menu_group(look, "Send to session")];
    for index in crate::app::db::ask_sessions(app) {
        let name = app.panes[index].name.as_str();
        items.push(item(look, name, false, beside(BesideMsg::PutInto(index))));
    }
    items
}

/// What the Clear button beside the row count sends.
pub(super) fn clear_rows() -> Msg {
    db(DbMsg::Grid(GridMsg::ClearRows))
}
