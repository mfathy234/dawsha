//! The native Databases screen: connections and the explorer on the left, the query and its
//! results on the right. Built only from the design system (`crate::ui`).

use crate::app::db::{DbMsg, DbOp};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Kind, Look, Role, Verb};
use iced::widget::{column, row, stack};

mod connection_form;
mod document;
mod explorer;

use connection_form::connection_form;
use document::query;
use explorer::{connection_bar, side};
use iced::{Element, Length};

fn db(message: DbMsg) -> Msg {
    Msg::Databases(message)
}

fn run(op: DbOp) -> Msg {
    db(DbMsg::Run(op))
}

/// Draws the database workspace.
pub(super) fn databases_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.db;
    let body: Element<'_, Msg> = if state.connections.is_empty() && !state.busy {
        ui::page(
            &look,
            ui::empty(
                &look,
                "No database connections yet",
                "Add a SQL Server, PostgreSQL, MySQL, SQLite or MongoDB connection to browse its tables and run queries.",
                vec![
                    ui::btn(&look, Kind::Primary, "New connection")
                        .on_press(db(DbMsg::OpenForm))
                        .into(),
                    ui::btn(&look, Kind::Default, "Discover local databases")
                        .on_press(run(DbOp::Discover))
                        .into(),
                ],
            ),
        )
    } else {
        column![
            connection_bar(&look, app),
            row![
                side(&look, app),
                column![document_tabs(&look, app), active_document(&look, app)]
                    .height(Length::Fill)
                    .width(Length::Fill)
            ]
            .height(Length::Fill)
        ]
        .spacing(ui::tokens::SP3)
        .into()
    };
    let screen: Element<'_, Msg> = body;
    if let Some((_, name)) = state.remove_pending.as_ref() {
        let dialog = ui::confirm(
                &look,
                Verb::Remove,
                "connection",
                name,
                "and its saved password or connection string are removed from this computer. The database itself is not changed.",
                db(DbMsg::ConfirmRemove(true)),
                db(DbMsg::ConfirmRemove(false)),
            );
        return ui::modal(&look, screen, dialog, db(DbMsg::ConfirmRemove(false)));
    }
    if state.connection_dialog_open && !state.discovery_open {
        return ui::modal(
            &look,
            screen,
            ui::dialog_card(&look, 720.0, connection_form(&look, app)),
            db(DbMsg::CloseForm),
        );
    }
    if let Some((column, value)) = state.inspected_cell.as_ref() {
        let content = column![
            ui::t(&look, Role::SectionTitle, column.clone()),
            ui::t(&look, Role::MonoSm, value.clone()),
            ui::btn(&look, Kind::Default, "Close").on_press(db(DbMsg::CloseInspectCell)),
        ]
        .spacing(ui::tokens::SP3);
        return ui::modal(
            &look,
            screen,
            ui::dialog_card(&look, 620.0, content),
            db(DbMsg::CloseInspectCell),
        );
    }
    if let Some((_, name, sql_kind)) = state.write_pending.as_ref() {
        let title = format!("Run {sql_kind} on {name}?");
        let message = ui::t(&look, Role::Body, format!("This {sql_kind} statement can change the database connected through {name}. It will run only after you confirm.")).into();
        let actions = vec![
            ui::btn(&look, Kind::Default, "Cancel")
                .on_press(db(DbMsg::ConfirmWrite(false)))
                .into(),
            ui::btn(&look, Kind::Danger, format!("Run {sql_kind} on {name}"))
                .on_press(db(DbMsg::ConfirmWrite(true)))
                .into(),
        ];
        return ui::modal(
            &look,
            screen,
            ui::dialog_frame(&look, title, message, actions),
            db(DbMsg::ConfirmWrite(false)),
        );
    }
    if let Some((_, name)) = state.saved_remove_pending.as_ref() {
        let dialog = ui::confirm(
            &look,
            Verb::Delete,
            "saved query",
            name,
            "is deleted from this connection's saved queries.",
            db(DbMsg::ConfirmSavedRemove(true)),
            db(DbMsg::ConfirmSavedRemove(false)),
        );
        return ui::modal(&look, screen, dialog, db(DbMsg::ConfirmSavedRemove(false)));
    }
    if state.clear_history_pending {
        let connection = state
            .connections
            .iter()
            .find(|value| value["id"].as_str() == Some(&state.selected))
            .and_then(|value| value["name"].as_str())
            .unwrap_or("connection");
        let dialog = ui::dialog_frame(
            &look,
            format!("Clear history for {connection}?"),
            ui::t(
                &look,
                Role::Body,
                format!("Recent queries for {connection} will be removed."),
            )
            .into(),
            vec![
                ui::btn(&look, Kind::Default, "Cancel")
                    .on_press(db(DbMsg::ConfirmClearHistory(false)))
                    .into(),
                ui::btn(
                    &look,
                    Kind::Danger,
                    format!("Clear history for {connection}"),
                )
                .on_press(db(DbMsg::ConfirmClearHistory(true)))
                .into(),
            ],
        );
        return ui::modal(&look, screen, dialog, db(DbMsg::ConfirmClearHistory(false)));
    }
    if state.discovery_open {
        let mut choices = row![].spacing(ui::tokens::SP2);
        for (index, candidate) in state.candidates.iter().enumerate() {
            let label = if candidate.file.is_some() {
                format!(
                    "{} · {}",
                    candidate.name,
                    candidate.file.as_deref().map_or_else(
                        || "SQLite file".into(),
                        |path| path.to_string_lossy().into_owned()
                    )
                )
            } else {
                format!("{} · {}:{}", candidate.name, candidate.host, candidate.port)
            };
            choices = choices.push(
                ui::btn(&look, Kind::Default, label).on_press(db(DbMsg::PickCandidate(index))),
            );
        }
        let content = column![ui::t(&look, Role::Body, "Choose a local service to fill in connection details. Dawsha will not connect until you test or save it."), choices.wrap(), ui::btn(&look, Kind::Ghost, "Cancel").on_press(db(DbMsg::PickCandidate(usize::MAX)))].spacing(ui::tokens::SP3);
        return ui::modal(
            &look,
            screen,
            ui::dialog_card(&look, 620.0, content),
            db(DbMsg::PickCandidate(usize::MAX)),
        );
    }
    if state.catalog_menu_open {
        let items = state
            .database_catalogs
            .iter()
            .map(|database| {
                ui::menu_item(
                    &look,
                    ui::Lead::None,
                    database.clone(),
                    None,
                    database == &state.database,
                    Some(db(DbMsg::SelectDatabase(database.clone()))),
                )
            })
            .collect();
        return stack![
            screen,
            ui::popup_layer(
                ui::menu(&look, 300.0, items),
                ui::Anchor::TopEnd(ui::tokens::SP4),
                db(DbMsg::ToggleCatalogs),
            )
        ]
        .into();
    }
    screen
}

fn document_tabs<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let has_edit = app.db.edit_row.is_some() || app.db.busy;
    let mut tabs = Vec::new();
    for query in &app.db.query_tabs {
        let mut tab = ui::tab_maybe(
            format!("Query {}", query.id),
            app.db.active_document == crate::app::db::DbDocument::Query
                && app.db.active_query_id == query.id,
            (!has_edit).then_some(db(DbMsg::SelectQueryDocument(query.id))),
        );
        tab.extra = Some(ui::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Close query tab",
            IconSize::Sm,
            false,
            (app.db.query_tabs.len() > 1 && !has_edit)
                .then_some(db(DbMsg::CloseQueryDocument(query.id))),
        ));
        tabs.push(tab);
    }
    for table in &app.db.open_tables {
        let mut tab = ui::tab_maybe(
            table.clone(),
            app.db.active_document == crate::app::db::DbDocument::Table && app.db.table == *table,
            (!has_edit).then_some(db(DbMsg::Table(table.clone()))),
        );
        tab.extra = Some(ui::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Close table tab",
            IconSize::Sm,
            false,
            (!has_edit).then_some(db(DbMsg::CloseTableDocument(table.clone()))),
        ));
        tabs.push(tab);
    }
    let new_query = ui::icon_btn(
        look,
        icons::PLUS,
        "New query",
        IconSize::Md,
        false,
        (!has_edit).then_some(db(DbMsg::QueryDocument)),
    );
    row![ui::tabs(look, true, tabs), new_query]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center)
        .wrap()
        .into()
}

fn active_document<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    match app.db.active_document {
        crate::app::db::DbDocument::Query => query(look, app),
        crate::app::db::DbDocument::Table => crate::view::db::document::table_document(look, app),
    }
}
