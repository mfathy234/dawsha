//! Handles the Databases workspace's actions.

use super::grid_update::restore_scroll;
use super::run::{load, send};
use super::{Confirm, DbMenu, DbMsg, DbOp, DocKind, SaveDialog};
use crate::app::{App, Msg};
use dawsha_db::{edit_apply::Engine, sql_policy, sql_text};
use iced::widget::text_editor;
use iced::Task;

/// Rows a new query on a table asks for.
const QUERY_ROWS: usize = 100;

/// The selection, or the statement the cursor is in.
pub(super) fn statement(editor: &text_editor::Content) -> String {
    if let Some(selected) = editor.selection().filter(|s| !s.trim().is_empty()) {
        return selected.trim().to_owned();
    }
    let text = editor.text();
    let cursor = editor.cursor().position;
    let before: usize = text
        .split_inclusive('\n')
        .take(cursor.line)
        .map(str::len)
        .sum();
    statement_offset(&text, before.saturating_add(cursor.column))
}

fn statement_offset(text: &str, offset: usize) -> String {
    let mut at = offset.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    sql_text::statement_at(text, at).trim().to_owned()
}

/// Applies a database screen event or starts its background work.
pub(crate) fn update(app: &mut App, message: DbMsg) -> Task<Msg> {
    match message {
        DbMsg::Finished(result) => super::finished::finished(app, *result),
        DbMsg::Grid(message) => super::grid_update::grid(app, message),
        DbMsg::Answer(yes) => super::answers::answer(app, yes),
        DbMsg::Load => load(app),
        DbMsg::CopyText(text) => iced::clipboard::write(text),
        DbMsg::Demo(spec) => {
            let (name, table) = match spec.split_once('/') {
                Some((name, table)) => (name.to_owned(), Some(table.to_owned())),
                None => (spec, None),
            };
            app.db.demo = Some((name, table));
            if app.db.loaded {
                return super::finished::demo(app);
            }
            Task::none()
        }
        message @ (DbMsg::OpenForm
        | DbMsg::EditConnection(_)
        | DbMsg::CloseForm
        | DbMsg::Field(..)
        | DbMsg::Toggle(..)
        | DbMsg::ConnectionMode(_)
        | DbMsg::BrowseFile
        | DbMsg::FilePicked(_)
        | DbMsg::Test
        | DbMsg::Save
        | DbMsg::Discover
        | DbMsg::PickCandidate(_)
        | DbMsg::CloseDiscovery) => super::form::form(app, message),
        message @ (DbMsg::Menu(_)
        | DbMsg::SwitchConnection(_)
        | DbMsg::AskRemove(_)
        | DbMsg::SelectDatabase(_)
        | DbMsg::SelectSchema(_)
        | DbMsg::Filter(_)
        | DbMsg::RefreshTables
        | DbMsg::ToggleTable(_)
        | DbMsg::OpenTable(..)) => explorer(app, message),
        message => document(app, message),
    }
}

/// Uses another connection; its tabs close, so pending changes are asked about first.
pub(super) fn switch(app: &mut App, id: String) -> Task<Msg> {
    app.db.reset_workspace();
    app.db.selected = id;
    super::finished::open_selected(app)
}

fn explorer(app: &mut App, message: DbMsg) -> Task<Msg> {
    match message {
        DbMsg::Menu(menu) => {
            app.db.menu = menu.filter(|m| app.db.menu != Some(*m));
            match app.db.menu {
                Some(DbMenu::Saved) => return send(app, DbOp::LoadSaved, None),
                Some(DbMenu::History) => return send(app, DbOp::LoadHistory, None),
                _ => {}
            }
        }
        DbMsg::SwitchConnection(id) => {
            app.db.menu = None;
            if id == app.db.selected || !app.db.connections.iter().any(|c| c["id"] == id.as_str()) {
                return Task::none();
            }
            if app.db.pending_changes() > 0 {
                app.db.confirm = Some(Confirm::Switch { id });
                return Task::none();
            }
            return switch(app, id);
        }
        DbMsg::AskRemove(id) => {
            app.db.menu = None;
            let name = app
                .db
                .connections
                .iter()
                .find(|c| c["id"] == id.as_str())
                .and_then(|c| c["name"].as_str())
                .unwrap_or("connection")
                .to_owned();
            app.db.confirm = Some(Confirm::RemoveConnection { id, name });
        }
        DbMsg::SelectDatabase(database) => {
            app.db.menu = None;
            if database == app.db.selected_database || !app.db.database_catalogs.contains(&database)
            {
                return Task::none();
            }
            app.db.reset_explorer();
            app.db
                .database_by_connection
                .insert(app.db.selected.clone(), database.clone());
            app.db.selected_database = database;
            return super::finished::open_selected(app);
        }
        DbMsg::SelectSchema(schema) => {
            app.db.menu = None;
            app.db.schema = schema;
            app.db.filter.clear();
            app.db.expanded.clear();
            app.db.table_columns.clear();
            app.db.tables.clear();
            return super::finished::open_selected(app);
        }
        DbMsg::Filter(filter) => {
            app.db.filter = filter;
            return super::finished::open_selected(app);
        }
        DbMsg::RefreshTables => {
            app.db.expanded.clear();
            app.db.table_columns.clear();
            return super::finished::open_selected(app);
        }
        DbMsg::ToggleTable(table) => {
            if let Some(at) = app.db.expanded.iter().position(|t| *t == table) {
                app.db.expanded.remove(at);
            } else {
                app.db.expanded.push(table.clone());
                if !app.db.table_columns.contains_key(&table) {
                    let schema = app.db.schema.clone();
                    return send(app, DbOp::Columns { schema, table }, None);
                }
            }
        }
        DbMsg::OpenTable(table, keep) => {
            app.db.menu = None;
            leave_cell(app);
            if let Some(id) = app.db.open_table(&table, keep) {
                let schema = app.db.schema.clone();
                return send(app, DbOp::Preview { schema, table }, Some(id));
            }
            return restore_scroll(app.db.active_doc());
        }
        _ => {}
    }
    Task::none()
}

/// Keeps the text being typed in a cell before the screen moves to something else.
pub(super) fn leave_cell(app: &mut App) {
    if let Some(doc) = app.db.active_doc_mut() {
        super::grid_update::commit(doc);
    }
}

fn document(app: &mut App, message: DbMsg) -> Task<Msg> {
    match message {
        DbMsg::NewQuery | DbMsg::QueryTable => {
            if app.db.selected.is_empty() || app.db.engine() == "mongodb" {
                return Task::none();
            }
            leave_cell(app);
            let text = table_query(app);
            app.db.new_query(&text);
            return iced::widget::operation::focus(iced::widget::Id::new("db-sql"));
        }
        DbMsg::Activate(id) => {
            leave_cell(app);
            app.db.menu = None;
            if app.db.docs.iter().any(|d| d.id == id) {
                app.db.active = Some(id);
            }
            return restore_scroll(app.db.active_doc());
        }
        DbMsg::Keep(id) => {
            if let Some(doc) = app.db.doc_mut(id) {
                doc.keep = true;
            }
        }
        DbMsg::Close(id) => {
            app.db.menu = None;
            if let Some(doc) = app.db.doc_mut(id) {
                super::grid_update::commit(doc);
                if doc.pending() > 0 {
                    app.db.confirm = Some(Confirm::CloseDoc { doc: id });
                } else {
                    app.db.close_doc(id);
                    return restore_scroll(app.db.active_doc());
                }
            }
        }
        DbMsg::Edit(action) => {
            if let Some(doc) = app.db.active_doc_mut() {
                doc.editor.perform(action);
            }
        }
        DbMsg::Run => return run_query(app),
        DbMsg::Explain => return explain(app),
        DbMsg::Stop => {
            let doc = app.db.active_doc().map(|d| (d.id, d.running));
            if let Some((id, Some(request))) = doc {
                return send(app, DbOp::Cancel { request }, Some(id));
            }
        }
        DbMsg::ResizeEditor(height) => app.db.resize_query_editor(height),
        message @ (DbMsg::AskSave
        | DbMsg::SaveName(_)
        | DbMsg::ConfirmSave
        | DbMsg::CloseSave
        | DbMsg::UseSaved(_)
        | DbMsg::AskDeleteSaved(_)
        | DbMsg::UseHistory(_)
        | DbMsg::AskClearHistory) => return queries(app, message),
        DbMsg::Export(format, save) => return super::export::export(app, format, save, false),
        DbMsg::Exported(doc, result) => super::export::exported(app, doc, result),
        DbMsg::CloseInspect => app.db.inspect = None,
        _ => {}
    }
    Task::none()
}

fn table_query(app: &App) -> String {
    let engine = match app.db.engine() {
        "postgres" => Engine::Postgres,
        "mysql" => Engine::Mysql,
        "sqlserver" => Engine::SqlServer,
        "sqlite" => Engine::Sqlite,
        _ => return String::new(),
    };
    match app.db.active_doc().map(|d| &d.kind) {
        Some(DocKind::Table { schema, table }) => {
            sql_text::preview_sql(engine, schema, table, QUERY_ROWS)
        }
        _ => String::new(),
    }
}

fn target(app: &App) -> String {
    let name = app.db.connection_text("name");
    if app.db.engine() == "sqlserver" && !app.db.selected_database.is_empty() {
        format!("{name} · {}", app.db.selected_database)
    } else {
        name.to_owned()
    }
}

/// The document that may run something now, and its statement.
fn ready(app: &mut App) -> Option<(u64, String)> {
    app.db.menu = None;
    let doc = app.db.active_doc()?;
    if !matches!(doc.kind, DocKind::Query { .. }) || doc.running.is_some() {
        return None;
    }
    let sql = statement(&doc.editor);
    (!sql.is_empty()).then_some((doc.id, sql))
}

fn run_query(app: &mut App) -> Task<Msg> {
    let Some((id, sql)) = ready(app) else {
        return Task::none();
    };
    if !sql_policy::is_write_statement(&sql) {
        return send(app, DbOp::Query { sql, write: false }, Some(id));
    }
    if app.db.read_only() {
        let message = format!(
            "{} is read only, so this statement was not run. Turn off read only on the connection to change data.",
            target(app)
        );
        if let Some(doc) = app.db.doc_mut(id) {
            doc.fail("The statement did not run", message);
            doc.summary = "Not run".into();
        }
    } else {
        app.db.confirm = Some(Confirm::Write { doc: id, sql });
    }
    Task::none()
}

fn explain(app: &mut App) -> Task<Msg> {
    match ready(app) {
        Some((id, sql)) => send(app, DbOp::Explain { sql }, Some(id)),
        None => Task::none(),
    }
}

fn set_sql(app: &mut App, sql: &str) {
    if let Some(doc) = app.db.active_doc_mut() {
        doc.editor = text_editor::Content::with_text(sql);
    }
}

fn queries(app: &mut App, message: DbMsg) -> Task<Msg> {
    match message {
        DbMsg::AskSave => {
            app.db.menu = None;
            let Some(doc) = app.db.active_doc_mut() else {
                return Task::none();
            };
            let sql = doc
                .editor
                .selection()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| doc.editor.text())
                .trim()
                .to_owned();
            if sql.is_empty() {
                doc.note = Some("Write a query to save first.".into());
                return Task::none();
            }
            let line = sql.split_whitespace().collect::<Vec<_>>().join(" ");
            app.db.save_dialog = Some(SaveDialog {
                name: line.chars().take(40).collect(),
                sql,
            });
            return iced::widget::operation::focus(iced::widget::Id::new("db-save-name"));
        }
        DbMsg::SaveName(name) => {
            if let Some(dialog) = app.db.save_dialog.as_mut() {
                dialog.name = name;
            }
        }
        DbMsg::ConfirmSave => {
            let Some(dialog) = app.db.save_dialog.as_ref() else {
                return Task::none();
            };
            let name = dialog.name.trim().to_owned();
            if name.is_empty() || name.chars().count() > 80 {
                return Task::none();
            }
            let sql = dialog.sql.clone();
            app.db.save_dialog = None;
            let same = app
                .db
                .saved
                .iter()
                .find(|q| q.name.to_lowercase() == name.to_lowercase());
            if let Some(same) = same {
                app.db.confirm = Some(Confirm::ReplaceSaved {
                    id: same.id.clone(),
                    name: same.name.clone(),
                    sql,
                });
            } else {
                let op = DbOp::SaveQuery {
                    name,
                    sql,
                    update: None,
                };
                return send(app, op, None);
            }
        }
        DbMsg::CloseSave => app.db.save_dialog = None,
        DbMsg::UseSaved(id) => {
            app.db.menu = None;
            if let Some(sql) = app
                .db
                .saved
                .iter()
                .find(|q| q.id == id)
                .map(|q| q.sql.clone())
            {
                set_sql(app, &sql);
            }
        }
        DbMsg::AskDeleteSaved(id) => {
            app.db.menu = None;
            if let Some(query) = app.db.saved.iter().find(|q| q.id == id) {
                let name = query.name.clone();
                app.db.confirm = Some(Confirm::DeleteSaved { id, name });
            }
        }
        DbMsg::UseHistory(index) => {
            app.db.menu = None;
            if let Some(sql) = app.db.history.get(index).map(|h| h.sql.clone()) {
                set_sql(app, &sql);
            }
        }
        DbMsg::AskClearHistory => {
            app.db.menu = None;
            app.db.confirm = Some(Confirm::ClearHistory);
        }
        _ => {}
    }
    Task::none()
}
