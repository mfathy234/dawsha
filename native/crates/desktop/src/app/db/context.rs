//! The right-click menus of a table in the list and of a cell in the grid.

use super::{Context, ContextMenu, DbMsg, DocKind, GridMsg, Mode};
use crate::app::{App, Msg};
use dawsha_db::{edit_apply::Engine, grid::cell_text, sql_text, types::DbCell};
use iced::Task;

/// One line of a context menu.
#[derive(Debug, Clone)]
pub(crate) enum Entry {
    /// A choice: its words, the key that does the same and what it sends.
    Item {
        label: String,
        hint: Option<String>,
        send: DbMsg,
    },
    /// A rule between groups.
    Rule,
}

fn item(label: impl Into<String>, hint: &str, send: DbMsg) -> Entry {
    Entry::Item {
        label: label.into(),
        hint: (!hint.is_empty()).then(|| hint.to_owned()),
        send,
    }
}

/// The row as a JSON object with its columns in the order shown.
fn row_json(columns: &[String], row: &[DbCell]) -> String {
    let fields: Vec<String> = columns
        .iter()
        .zip(row)
        .map(|(name, value)| format!("  {}: {value}", DbCell::from(name.as_str())))
        .collect();
    format!("{{\n{}\n}}", fields.join(",\n"))
}

fn cell_entries(app: &App, row: usize, column: usize) -> Vec<Entry> {
    let Some(doc) = app.db.active_doc() else {
        return Vec::new();
    };
    let Some(result) = doc.result.as_deref() else {
        return Vec::new();
    };
    let Some(name) = result.columns.get(column) else {
        return Vec::new();
    };
    let values: Vec<DbCell> = (0..result.columns.len())
        .map(|at| doc.value(row, at))
        .collect();
    let text = values.iter().map(cell_text).collect::<Vec<_>>().join("\t");
    let grid = |message| DbMsg::Grid(message);
    let copy = DbMsg::CopyText;
    let mut entries = vec![
        item(
            "Copy value",
            "Ctrl+C",
            copy(cell_text(&doc.value(row, column))),
        ),
        item("Copy row", "Tab separated", copy(text)),
        item(
            "Copy row as JSON",
            "",
            copy(row_json(&result.columns, &values)),
        ),
        item("Copy column name", "", copy(name.clone())),
        Entry::Rule,
    ];
    let mut view = "Enter";
    if let Some(edits) = &doc.edits {
        view = "Shift+Enter";
        let delete = if !edits.deletes_rows() {
            None
        } else if edits.is_gone(row) {
            Some(item("Undo delete", "", grid(GridMsg::Undo(row))))
        } else {
            let label = format!("Delete {}", edits.label(doc.rows(), row));
            Some(item(label, "", grid(GridMsg::AskDelete(row))))
        };
        entries.push(item("Edit cell", "F2", grid(GridMsg::Edit(row, column))));
        if app.db.engine() != "redis" {
            entries.push(item(
                "Set NULL",
                crate::system_words::on("Delete", "Ctrl+Delete"),
                grid(GridMsg::SetNull),
            ));
        }
        if let Some(delete) = delete {
            entries.push(delete);
        }
        entries.push(Entry::Rule);
    }
    entries.push(item(
        "View value",
        view,
        grid(GridMsg::Inspect(row, column)),
    ));
    entries
}

fn table_entries(app: &App, table: &str) -> Vec<Entry> {
    let mut entries = vec![item("Open", "", DbMsg::OpenTable(table.to_owned(), true))];
    if app.db.engine() != "mongodb" {
        entries.push(item(
            "Query in a new tab",
            "",
            DbMsg::QueryNamed(table.to_owned()),
        ));
    }
    if app.db.engine() != "redis" {
        let open = app.db.expanded.iter().any(|t| t == table);
        let columns = if open { "Hide columns" } else { "Show columns" };
        entries.push(item(columns, "", DbMsg::ToggleTable(table.to_owned())));
    }
    entries.extend([
        Entry::Rule,
        item("Copy name", "", DbMsg::CopyText(table.to_owned())),
    ]);
    entries
}

/// The lines of the open menu.
pub(crate) fn entries(app: &App, on: &Context) -> Vec<Entry> {
    match on {
        Context::Table(table) => table_entries(app, table),
        Context::Cell(row, column) => cell_entries(app, *row, *column),
    }
}

/// The messages of the open menu's choices, in order.
fn choices(app: &App) -> Vec<DbMsg> {
    let Some(menu) = &app.db.context else {
        return Vec::new();
    };
    entries(app, &menu.on)
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Item { send, .. } => Some(send),
            Entry::Rule => None,
        })
        .collect()
}

/// Opens the menu of `on`, picking a right-pressed cell first.
pub(super) fn open(app: &mut App, on: Context, keyboard: bool) -> Task<Msg> {
    if let Context::Cell(row, column) = on {
        let task = super::grid_update::grid(app, GridMsg::Pick(row, column));
        let picked = app.db.active_doc().and_then(|d| d.grid.picked);
        if picked != Some((row, column)) {
            return task;
        }
    }
    app.db.menu = None;
    app.db.context = Some(ContextMenu {
        on,
        keyboard,
        current: 0,
    });
    Task::none()
}

/// Opens the menu for what the keyboard is on: the picked cell, else the shown table.
pub(super) fn open_by_key(app: &mut App) -> Task<Msg> {
    let Some(doc) = app.db.active_doc() else {
        return Task::none();
    };
    let cell = doc.grid.picked.filter(|_| doc.mode == Mode::Data);
    let on = match (cell, &doc.kind) {
        (Some((row, column)), _) => Context::Cell(row, column),
        (None, DocKind::Table { table, .. }) => Context::Table(table.clone()),
        (None, DocKind::Query { .. }) => return Task::none(),
    };
    open(app, on, true)
}

/// Moves the highlight through the choices, round at the ends.
pub(super) fn step(app: &mut App, down: bool) {
    let count = choices(app).len();
    if let Some(menu) = app.db.context.as_mut().filter(|_| count > 0) {
        let by = if down { 1 } else { count - 1 };
        menu.current = (menu.current + by) % count;
    }
}

/// Carries out a choice, the highlighted one when none is named.
pub(super) fn run(app: &mut App, send: Option<DbMsg>) -> Task<Msg> {
    let send = send.or_else(|| {
        let at = app.db.context.as_ref()?.current;
        choices(app).into_iter().nth(at)
    });
    app.db.context = None;
    send.map_or_else(Task::none, |message| super::update(app, message))
}

/// "Query in a new tab": a query on that table.
pub(super) fn query_table(app: &mut App, table: &str) -> Task<Msg> {
    if app.db.engine() == "redis" {
        let kind = app
            .db
            .tables
            .iter()
            .find(|key| key.name == table)
            .map_or("string", |key| key.kind.as_str());
        let text = dawsha_db::redis_command::browse_text(kind, table);
        super::messages::leave_cell(app);
        app.db.new_query(&text);
        return iced::widget::operation::focus(iced::widget::Id::new("db-sql"));
    }
    let engine = super::source::engine(app.db.engine());
    let Some(engine @ (Engine::Sqlite | Engine::Postgres | Engine::Mysql | Engine::SqlServer)) =
        engine
    else {
        return Task::none();
    };
    super::messages::leave_cell(app);
    let text = sql_text::preview_sql(engine, &app.db.schema, table, super::messages::QUERY_ROWS);
    app.db.new_query(&text);
    iced::widget::operation::focus(iced::widget::Id::new("db-sql"))
}
