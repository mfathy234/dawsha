//! The document tabs and what is under them.

use super::{db, menus, query, table};
use crate::app::db::{DbMsg, Doc, DocKind};
use crate::app::{App, Msg};
use crate::ui::doc_tabs::{doc_tabs, DocTab};
use crate::ui::{self, icons, Kind, Look, Role};
use iced::widget::{column, container, Space};
use iced::{Element, Length};

/// The tab strip.
pub(super) fn tabs<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let engine = app.db.engine();
    let items = app
        .db
        .docs
        .iter()
        .map(|doc| DocTab {
            icon: match doc.kind {
                DocKind::Table { .. } => icons::TABLE,
                DocKind::Query { .. } => icons::TERMINAL,
            },
            title: doc.title(engine),
            active: app.db.active == Some(doc.id),
            on_press: db(DbMsg::Activate(doc.id)),
            on_keep: db(DbMsg::Keep(doc.id)),
            on_close: db(DbMsg::Close(doc.id)),
        })
        .collect();
    container(doc_tabs(look, items))
        .height(Length::Fixed(super::TABS))
        .into()
}

/// The shown document, or the start view.
pub(super) fn shown<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    match app.db.active_doc() {
        Some(doc) => document(look, app, doc),
        None => start(look, app),
    }
}

fn document<'a>(look: &Look, app: &'a App, doc: &'a Doc) -> Element<'a, Msg> {
    match doc.kind {
        DocKind::Table { .. } => table::document(look, app, doc),
        DocKind::Query { .. } => query::document(look, app, doc),
    }
}

fn start<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let Some(value) = app.db.connection() else {
        return Space::new().into();
    };
    let access = if app.db.read_only() {
        "Read only"
    } else {
        "Read & write"
    };
    let database = if app.db.selected_database.is_empty() {
        app.db.connection_text("database")
    } else {
        &app.db.selected_database
    };
    let mut detail = menus::connection_detail(value).replace("   ·   ", " · ");
    for part in [database, access] {
        if !part.is_empty() {
            detail = format!("{detail} · {part}");
        }
    }
    let mut content = column![
        ui::t(
            look,
            Role::DialogTitle,
            app.db.connection_text("name").to_owned()
        ),
        ui::t(look, Role::Secondary, detail),
        ui::t(
            look,
            Role::Body,
            if app.db.engine() == "redis" {
                "Pick a key on the left to see its value, or write a command."
            } else {
                "Pick a table on the left to see its rows, or write a query."
            }
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_x(iced::Alignment::Center);
    if app.db.engine() != "mongodb" {
        content = content.push(
            ui::btn(look, Kind::Default, "New query")
                .icon(icons::TERMINAL)
                .on_press(db(DbMsg::NewQuery)),
        );
    }
    container(content).center(Length::Fill).into()
}
