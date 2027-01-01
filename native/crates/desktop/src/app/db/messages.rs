//! Handles the Databases workspace's actions.

use super::grid_update::restore_scroll;
use super::run::{load, send};
use super::{Confirm, DbMenu, DbMsg, DbOp, DocKind};
use crate::app::{App, Msg};
use dawsha_db::{edit_apply::Engine, sql_policy, sql_text};
use iced::widget::text_editor;
use iced::Task;

/// Rows a new query on a table asks for.
pub(super) const QUERY_ROWS: usize = 100;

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

fn redis_line(editor: &text_editor::Content) -> String {
    if let Some(selected) = editor.selection().filter(|text| !text.trim().is_empty()) {
        return selected.trim().to_owned();
    }
    editor
        .text()
        .lines()
        .nth(editor.cursor().position.line)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn statement_offset(text: &str, offset: usize) -> String {
    let mut at = offset.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    sql_text::statement_at(text, at).trim().to_owned()
}

/// Applies a database screen event or starts its background work, then lets the pane beside the terminals follow.
pub(crate) fn update(app: &mut App, message: DbMsg) -> Task<Msg> {
    let inside = super::beside::takes_keys(&message) && super::beside::shown(app);
    let task = apply(app, message);
    if inside && super::beside::shown(app) {
        super::beside::take_keys(app);
    }
    Task::batch([task, super::beside::settle(app)])
}

/// Applies one event.
pub(super) fn apply(app: &mut App, message: DbMsg) -> Task<Msg> {
    match message {
        DbMsg::Beside(message) => super::beside::update(app, message),
        DbMsg::Finished(result) => super::finished::finished(app, *result),
        DbMsg::Agent(message) => super::agents::update(app, *message),
        DbMsg::Grid(message) => super::grid_update::grid(app, message),
        DbMsg::Answer(yes) => super::answers::answer(app, yes),
        DbMsg::ReadOnly(on) => read_only(app, on),
        DbMsg::Load => load(app),
        DbMsg::AskAgent => super::ask::ask(app),
        DbMsg::AskError => crate::app::db_error(app),
        DbMsg::AskSession(index) => super::ask::into_session(app, index),
        DbMsg::AskNew(index) => super::ask::into_new(app, index),
        DbMsg::Context(on) => super::context::open(app, on, false),
        DbMsg::ContextAt(x, y) => {
            app.db.pointer = (x, y);
            Task::none()
        }
        DbMsg::ContextKey => super::context::open_by_key(app),
        DbMsg::ContextStep(down) => {
            super::context::step(app, down);
            Task::none()
        }
        DbMsg::ContextRun(message) => super::context::run(app, Some(*message)),
        DbMsg::ContextEnter => super::context::run(app, None),
        DbMsg::ContextClose => {
            app.db.context = None;
            Task::none()
        }
        DbMsg::QueryNamed(table) => super::context::query_table(app, &table),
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

fn read_only(app: &mut App, on: bool) -> Task<Msg> {
    if app.db.read_only() == on || app.db.selected.is_empty() {
        return Task::none();
    }
    if on && app.db.pending_changes() > 0 {
        if let Some(doc) = app.db.active_doc_mut() {
            doc.note = Some("Save or discard the pending changes first.".into());
        }
        return Task::none();
    }
    if on {
        return send(app, DbOp::ReadOnly { on }, None);
    }
    app.db.confirm = Some(Confirm::AllowChanges {
        id: app.db.selected.clone(),
        name: app.db.connection_text("name").to_owned(),
    });
    Task::none()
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
            app.db.hold_cells();
            if app.db.pending_changes() > 0 {
                app.db.confirm = Some(Confirm::Switch {
                    id,
                    database: String::new(),
                });
                return Task::none();
            }
            return switch(app, id);
        }
        DbMsg::AskRemove(id) => {
            app.db.menu = None;
            app.db.hold_cells();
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
            app.db.explorer_more = false;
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
            let text = if app.db.engine() == "redis" {
                app.db
                    .active_doc()
                    .and_then(|doc| match &doc.kind {
                        DocKind::Table { table, .. } => {
                            let kind = app
                                .db
                                .tables
                                .iter()
                                .find(|key| key.name == *table)
                                .map_or("string", |key| key.kind.as_str());
                            Some(dawsha_db::redis_command::browse_text(kind, table))
                        }
                        _ => None,
                    })
                    .unwrap_or_default()
            } else {
                table_query(app)
            };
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
                if doc.unsaved() > 0 {
                    app.db.confirm = Some(Confirm::CloseDoc { doc: id });
                } else {
                    app.db.close_doc(id);
                    return restore_scroll(app.db.active_doc());
                }
            }
        }
        DbMsg::Edit(action) => {
            if action.is_edit() {
                app.db.agents.person_typed();
            }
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
        DbMsg::EditorScrolled(offset) => {
            if let Some(doc) = app.db.active_doc_mut() {
                doc.editor_scroll = offset;
            }
        }
        message @ (DbMsg::AskSave
        | DbMsg::SaveName(_)
        | DbMsg::ConfirmSave
        | DbMsg::CloseSave
        | DbMsg::UseSaved(_)
        | DbMsg::AskDeleteSaved(_)
        | DbMsg::UseHistory(_)
        | DbMsg::AskClearHistory) => return super::queries::queries(app, message),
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
    if super::pick::per_database(app.db.engine()) && !app.db.selected_database.is_empty() {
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
    let sql = if app.db.engine() == "redis" {
        redis_line(&doc.editor)
    } else {
        statement(&doc.editor)
    };
    (!sql.is_empty()).then_some((doc.id, sql))
}

fn run_query(app: &mut App) -> Task<Msg> {
    let Some((id, sql)) = ready(app) else {
        return Task::none();
    };
    leave_cell(app);
    if app.db.doc_mut(id).is_some_and(|d| d.unsaved() > 0) {
        app.db.confirm = Some(Confirm::Rerun { doc: id, sql });
        return Task::none();
    }
    start(app, id, sql)
}

/// Sends a statement, asking first when it writes.
pub(super) fn start(app: &mut App, id: u64, sql: String) -> Task<Msg> {
    let engine = super::agents::place::engine(app.db.engine());
    let refusal = (app.db.engine() == "redis").then(|| dawsha_db::redis_command::class_of(&sql));
    if let Some(dawsha_db::redis_command::RedisClass::Refused(reason)) = refusal {
        if let Some(doc) = app.db.doc_mut(id) {
            doc.fail("The command did not run", reason.to_owned());
            doc.summary = "Not run".into();
        }
        return Task::none();
    }
    let writes = sql_policy::is_write_statement(engine, &sql);
    if !writes && !super::agents::doubtful(app, id, &sql) {
        return send(app, DbOp::Query { sql, write: false }, Some(id));
    }
    if app.db.read_only() {
        let message = if writes {
            format!(
                "{} is read only, so this statement was not run. Turn off read only on the connection to change data.",
                target(app)
            )
        } else {
            format!(
                "{} is read only and this statement from an agent is not certainly a plain read, so it was not run.",
                target(app)
            )
        };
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
    if app.db.engine() == "redis" {
        return Task::none();
    }
    match ready(app) {
        Some((id, sql)) => send(app, DbOp::Explain { sql }, Some(id)),
        None => Task::none(),
    }
}
