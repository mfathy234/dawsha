//! Message handling for the database workspace.

use super::{DbMsg, DbOp, DbPayload};
use crate::app::{App, Msg};
use dawsha_db::sql_policy;
use iced::widget::text_editor;
use serde_json::Value;

fn default_port(engine: &str) -> &'static str {
    match engine {
        "postgres" => "5432",
        "mysql" => "3306",
        "sqlserver" => "1433",
        "mongodb" => "27017",
        _ => "",
    }
}

/// Applies a database screen event or dispatches its background worker.
pub(crate) fn update(app: &mut App, message: DbMsg) -> iced::Task<Msg> {
    match message {
        DbMsg::OpenForm => {
            app.db.name.clear();
            app.db.engine = "postgres".into();
            app.db.host = "localhost".into();
            app.db.port = "5432".into();
            app.db.port_user_changed = false;
            app.db.database.clear();
            app.db.file.clear();
            app.db.user.clear();
            app.db.password.clear();
            app.db.connection_string.clear();
            app.db.connection_string_mode = false;
            app.db.ssl = false;
            app.db.read_only = true;
            app.db.auth_windows = false;
            app.db.connection_dialog_open = true;
            app.db.editing_connection = false;
            app.db.status.clear();
            iced::Task::none()
        }
        DbMsg::CloseForm => {
            app.db.connection_dialog_open = false;
            app.db.status.clear();
            iced::Task::none()
        }
        DbMsg::QueryDocument => {
            if app.db.edit_row.is_some() || app.db.busy {
                return iced::Task::none();
            }
            if app.db.new_query_tab().is_none() {
                app.db.status = "No more query documents can be opened.".into();
            }
            iced::Task::none()
        }
        DbMsg::SelectQueryDocument(id) => {
            if app.db.edit_row.is_some() || app.db.busy {
                return iced::Task::none();
            }
            app.db.select_query_tab(id);
            app.db.table.clear();
            app.db.status.clear();
            iced::Task::none()
        }
        DbMsg::CloseQueryDocument(id) => {
            if app.db.edit_row.is_some() || app.db.busy {
                return iced::Task::none();
            }
            app.db.close_query_tab(id);
            iced::Task::none()
        }
        DbMsg::ResizeQueryEditor(height) => {
            app.db.resize_query_editor(height);
            iced::Task::none()
        }
        DbMsg::ToggleCatalogs => {
            app.db.catalog_menu_open = !app.db.catalog_menu_open;
            iced::Task::none()
        }
        DbMsg::SelectDatabase(database) => {
            if app.db.busy || app.db.edit_row.is_some() {
                return iced::Task::none();
            }
            if app.db.select_database(&database) {
                app.db.status.clear();
                return super::run(app, DbOp::Explore);
            }
            iced::Task::none()
        }
        DbMsg::CloseTableDocument(table) => {
            if app.db.edit_row.is_some() || app.db.busy {
                return iced::Task::none();
            }
            app.db.open_tables.retain(|open| open != &table);
            if app.db.table == table {
                app.db.select_query_tab(app.db.active_query_id);
                app.db.edit_info = None;
            }
            iced::Task::none()
        }
        DbMsg::BrowseFile => {
            let root = app.db.project_root.clone();
            iced::Task::perform(
                async move {
                    let dialog = rfd::AsyncFileDialog::new()
                        .set_title("Choose a SQLite database")
                        .add_filter("SQLite database", &["db", "sqlite", "sqlite3"]);
                    let dialog = match root {
                        Some(path) => dialog.set_directory(path),
                        None => dialog,
                    };
                    dialog
                        .pick_file()
                        .await
                        .map(|file| file.path().display().to_string())
                },
                |path| Msg::Databases(DbMsg::FilePicked(path)),
            )
        }
        DbMsg::FilePicked(path) => {
            if app.db.connection_dialog_open {
                if let Some(path) = path {
                    app.db.file = path;
                }
            }
            iced::Task::none()
        }
        DbMsg::Load => super::run(app, DbOp::Load),
        DbMsg::Field(field, value) => {
            match field {
                "name" => app.db.name = value,
                "engine" => {
                    app.db.engine = value.clone();
                    if !app.db.port_user_changed {
                        app.db.port = default_port(&value).into();
                    }
                }
                "host" => app.db.host = value,
                "port" => {
                    app.db.port = value;
                    app.db.port_user_changed = true;
                }
                "database" => app.db.database = value,
                "file" => app.db.file = value,
                "user" => app.db.user = value,
                "password" => app.db.password = value,
                "connection_string" => app.db.connection_string = value,
                "filter" => {
                    app.db.filter = value;
                    return super::run(app, DbOp::Explore);
                }
                "query_name" => app.db.query_name = value,
                "select" => app.db.selected = value,
                _ => {}
            }
            iced::Task::none()
        }
        DbMsg::Toggle(field, value) => {
            match field {
                "ssl" => app.db.ssl = value,
                "read_only" => app.db.read_only = value,
                "auth_windows" => app.db.auth_windows = value,
                _ => {}
            }
            iced::Task::none()
        }
        DbMsg::ConnectionMode(enabled) => {
            app.db.connection_string_mode = enabled;
            app.db.status.clear();
            iced::Task::none()
        }
        DbMsg::Select(id) => {
            if app.db.edit_row.is_some() || app.db.busy {
                return iced::Task::none();
            }
            app.db.open_tables.clear();
            app.db.active_document = super::DbDocument::Query;
            app.db.result = None;
            app.db.selected = id;
            app.db.connection_dialog_open = true;
            app.db.editing_connection = true;
            super::run(app, DbOp::Edit)
        }
        DbMsg::SwitchConnection(id) => {
            if app.db.busy || app.db.edit_row.is_some() {
                return iced::Task::none();
            }
            if app.db.switch_connection(&id) {
                app.db.status = "Loading connection details.".into();
                return super::run(app, DbOp::Edit);
            }
            iced::Task::none()
        }
        DbMsg::SetQuery(sql) => {
            if app.db.busy || app.db.edit_row.is_some() {
                return iced::Task::none();
            }
            if app.db.active_document == super::DbDocument::Table {
                app.db.select_query_tab(app.db.active_query_id);
            }
            app.db.editor = text_editor::Content::with_text(&sql);
            app.db.result = None;
            app.db.plan = None;
            app.db.document_error = None;
            app.db.save_active_query();
            iced::Task::none()
        }
        DbMsg::EditCell(row, column) => {
            app.db.edit_value = app
                .db
                .result
                .as_ref()
                .and_then(|result| {
                    result.rows.get(row).and_then(|values| {
                        result
                            .columns
                            .iter()
                            .position(|name| name == &column)
                            .and_then(|index| values.get(index))
                    })
                })
                .map_or_else(String::new, Value::to_string);
            app.db.edit_row = Some(row);
            app.db.edit_column = column;
            iced::Task::none()
        }
        DbMsg::InspectCell(column, value) => {
            app.db.inspected_cell = Some((column, value));
            iced::Task::none()
        }
        DbMsg::CloseInspectCell => {
            app.db.inspected_cell = None;
            iced::Task::none()
        }
        DbMsg::CellValue(value) => {
            app.db.edit_value = value;
            iced::Task::none()
        }
        DbMsg::DiscardCell => {
            app.db.edit_row = None;
            app.db.edit_column.clear();
            app.db.edit_value.clear();
            iced::Task::none()
        }
        DbMsg::Page(next) => {
            let pages = app
                .db
                .result
                .as_ref()
                .map_or(1, |result| result.rows.len().div_ceil(100).max(1));
            app.db.page = if next {
                (app.db.page + 1).min(pages.saturating_sub(1))
            } else {
                app.db.page.saturating_sub(1)
            };
            iced::Task::none()
        }
        DbMsg::Table(table) => {
            if app.db.edit_row.is_some() || app.db.busy {
                return iced::Task::none();
            }
            app.db.save_active_query();
            app.db.table = table;
            if !app.db.open_tables.contains(&app.db.table) {
                app.db.open_tables.push(app.db.table.clone());
            }
            app.db.active_document = super::DbDocument::Table;
            app.db.columns.clear();
            super::run(app, DbOp::Preview)
        }
        DbMsg::Schema(schema) => {
            app.db.schema = schema;
            super::run(app, DbOp::Explore)
        }
        DbMsg::AskRemove(id) => {
            let name = app
                .db
                .connections
                .iter()
                .find(|item| item["id"].as_str() == Some(&id))
                .and_then(|item| item["name"].as_str())
                .unwrap_or("connection")
                .to_owned();
            app.db.remove_pending = Some((id, name));
            iced::Task::none()
        }
        DbMsg::ConfirmRemove(confirmed) => {
            let pending = app.db.remove_pending.take();
            if confirmed {
                if let Some((id, _)) = pending {
                    app.db.open_tables.clear();
                    app.db.active_document = super::DbDocument::Query;
                    app.db.result = None;
                    app.db.selected = id;
                    return super::run(app, DbOp::Remove);
                }
            }
            iced::Task::none()
        }
        DbMsg::ConfirmWrite(confirmed) => {
            let pending = app.db.write_pending.take();
            if confirmed {
                if let Some((_, _, sql)) = pending {
                    app.db.editor = text_editor::Content::with_text(&sql);
                    app.db.save_active_query();
                    app.db.write_confirmed = true;
                    app.db.query_running = true;
                    return super::run(app, DbOp::Query);
                }
            }
            iced::Task::none()
        }
        DbMsg::PickCandidate(index) => {
            if index == usize::MAX {
                app.db.discovery_open = false;
                return iced::Task::none();
            }
            if let Some(candidate) = app.db.candidates.get(index).cloned() {
                app.db.engine = match candidate.engine {
                    dawsha_db::types::Engine::SqlServer => "sqlserver",
                    dawsha_db::types::Engine::Postgres => "postgres",
                    dawsha_db::types::Engine::Mysql => "mysql",
                    dawsha_db::types::Engine::MongoDb => "mongodb",
                    dawsha_db::types::Engine::Sqlite => "sqlite",
                }
                .into();
                app.db.name = candidate.name;
                app.db.host = candidate.host;
                app.db.port = candidate.port.to_string();
                app.db.port_user_changed = true;
                app.db.file = candidate
                    .file
                    .map_or_else(String::new, |path| path.to_string_lossy().into_owned());
                app.db.database.clear();
                app.db.selected.clear();
                app.db.discovery_open = false;
                app.db.connection_dialog_open = true;
                app.db.editing_connection = false;
                app.db.status = "Candidate details filled in. Test and save to connect.".into();
            }
            iced::Task::none()
        }
        DbMsg::AskSavedRemove(id) => {
            if let Some(query) = app.db.saved.iter().find(|query| query.id == id) {
                app.db.saved_remove_pending = Some((id, query.name.clone()));
            }
            iced::Task::none()
        }
        DbMsg::ConfirmSavedRemove(confirmed) => {
            if confirmed && app.db.saved_remove_pending.is_some() {
                return super::run(app, DbOp::DeleteQuery);
            }
            app.db.saved_remove_pending = None;
            iced::Task::none()
        }
        DbMsg::RenameSaved(id) => {
            if let Some(query) = app.db.saved.iter().find(|query| query.id == id).cloned() {
                app.db.query_name = query.name;
                app.db.editor = text_editor::Content::with_text(&query.sql);
                app.db.save_active_query();
                app.db.rename_saved = Some(id);
                app.db.status = "Rename the query, then save it.".into();
            }
            iced::Task::none()
        }
        DbMsg::AskClearHistory => {
            app.db.clear_history_pending = true;
            iced::Task::none()
        }
        DbMsg::ConfirmClearHistory(confirmed) => {
            app.db.clear_history_pending = false;
            if confirmed {
                return super::run(app, DbOp::ClearHistory);
            }
            iced::Task::none()
        }
        DbMsg::Edit(action) => {
            app.db.editor.perform(action);
            app.db.save_active_query();
            iced::Task::none()
        }
        DbMsg::Export(format) => super::export(app, format),
        DbMsg::Run(DbOp::Query) => {
            let sql = app.db.editor.text();
            if sql_policy::is_write_statement(&sql) && !app.db.write_confirmed {
                if app
                    .db
                    .connections
                    .iter()
                    .find(|value| value["id"].as_str() == Some(&app.db.selected))
                    .is_some_and(|value| value["readOnly"].as_bool().unwrap_or(false))
                {
                    app.db.status =
                        "This connection is read only, so this statement was not run.".into();
                    return iced::Task::none();
                }
                let connection = app
                    .db
                    .connections
                    .iter()
                    .find(|value| value["id"].as_str() == Some(&app.db.selected))
                    .and_then(|value| value["name"].as_str())
                    .unwrap_or("connection")
                    .to_owned();
                let kind = sql_policy::change_kind(&sql);
                app.db.write_pending = Some((connection, kind, sql));
                return iced::Task::none();
            }
            super::run(app, DbOp::Query)
        }
        DbMsg::Run(op) => {
            if op == DbOp::Query && app.db.editor.text().trim().is_empty() {
                return iced::Task::none();
            }
            app.db.query_running = matches!(op, DbOp::Query | DbOp::Explain);
            app.db.document_error = None;
            app.db.save_active_query();
            super::run(app, op)
        }
        DbMsg::Finished(result) => {
            app.db.busy = false;
            app.db.query_running = false;
            let operation = result.op.clone();
            app.db.write_confirmed = false;
            match result.result {
                Ok(DbPayload::Connections(connections)) => {
                    app.db.connections = connections;
                    app.db.status = if app.db.connections.is_empty() {
                        "No database connections yet".into()
                    } else {
                        "Connections loaded".into()
                    };
                    if !app
                        .db
                        .connections
                        .iter()
                        .any(|value| value["id"].as_str() == Some(&app.db.selected))
                    {
                        app.db.selected = app
                            .db
                            .connections
                            .iter()
                            .find(|value| value["name"].as_str() == Some(&app.db.name))
                            .or_else(|| app.db.connections.first())
                            .and_then(|value| value["id"].as_str())
                            .unwrap_or("")
                            .to_owned();
                        if !app.db.selected.is_empty() {
                            return super::run(app, DbOp::Edit);
                        }
                    }
                    if !app.db.selected.is_empty() && app.db.status == "Connections loaded" {
                        return super::run(app, DbOp::Explore);
                    }
                }
                Ok(DbPayload::ConnectionSaved(connections)) => {
                    app.db.connections = connections;
                    app.db.connection_dialog_open = false;
                    app.db.status = "Connection saved.".into();
                    app.db.selected = app
                        .db
                        .connections
                        .iter()
                        .find(|value| value["name"].as_str() == Some(&app.db.name))
                        .and_then(|value| value["id"].as_str())
                        .unwrap_or("")
                        .to_owned();
                    return super::run(app, DbOp::Edit);
                }
                Ok(DbPayload::Explore(schemas, tables)) => {
                    if !schemas.contains(&app.db.schema) {
                        app.db.schema = schemas.first().cloned().unwrap_or_default();
                    }
                    app.db.schemas = schemas;
                    app.db.tables = tables;
                    app.db.status = if app.db.tables.is_empty() {
                        "No tables or views found.".into()
                    } else {
                        String::new()
                    };
                }
                Ok(DbPayload::Catalogs(catalogs)) => {
                    app.db.database_catalogs = catalogs;
                    app.db.catalog_menu_open = false;
                    if app.db.database_catalogs.is_empty() {
                        app.db.status = "No accessible database catalogs were found.".into();
                        app.db.document_error = Some((
                            DbOp::Catalogs,
                            "No accessible database catalogs were found.".into(),
                        ));
                        return iced::Task::none();
                    }
                    let remembered = app
                        .db
                        .database_by_connection
                        .get(&app.db.selected)
                        .cloned()
                        .filter(|name| app.db.database_catalogs.contains(name));
                    let configured = app
                        .db
                        .database_catalogs
                        .contains(&app.db.database)
                        .then(|| app.db.database.clone());
                    if let Some(database) = remembered
                        .or(configured)
                        .or_else(|| app.db.database_catalogs.first().cloned())
                    {
                        app.db.selected_database = database.clone();
                        app.db
                            .database_by_connection
                            .insert(app.db.selected.clone(), database);
                    }
                    return super::run(app, DbOp::Explore);
                }
                Ok(DbPayload::Columns(columns)) => {
                    app.db.columns = columns;
                    app.db.status = if app.db.columns.is_empty() {
                        "No columns found.".into()
                    } else {
                        String::new()
                    };
                }
                Ok(DbPayload::TableResult(result, info)) => {
                    app.db.columns = info
                        .columns
                        .iter()
                        .map(|column| format!("{}  ·  {}", column.name, column.kind))
                        .collect();
                    app.db.result = Some(result);
                    app.db.edit_info = Some(info);
                    app.db.edit_row = None;
                    app.db.page = 0;
                    app.db.status.clear();
                }
                Ok(DbPayload::History(history)) => {
                    app.db.history = history;
                    return super::run(app, DbOp::Explore);
                }
                Ok(DbPayload::Query(query)) => {
                    app.db.plan = None;
                    app.db.result = Some(query);
                    app.db.status = "Query completed.".into();
                    app.db.save_active_query();
                }
                Ok(DbPayload::Plan(plan)) => {
                    app.db.plan = Some(plan);
                    app.db.result = None;
                    app.db.status = "Execution plan ready.".into();
                    app.db.save_active_query();
                }
                Ok(DbPayload::Status(status)) => {
                    app.db.busy = status == "Cancellation requested.";
                    app.db.query_running = status == "Cancellation requested.";
                    app.db.status = status;
                }
                Ok(DbPayload::Saved(saved)) => {
                    app.db.saved = saved;
                    app.db.saved_remove_pending = None;
                    app.db.rename_saved = None;
                    app.db.status = "Query saved.".into();
                    return super::run(app, DbOp::LoadHistory);
                }
                Ok(DbPayload::Candidates(candidates)) => {
                    app.db.candidates = candidates;
                    app.db.discovery_open = true;
                    app.db.status = if app.db.candidates.is_empty() {
                        "No local databases found.".into()
                    } else {
                        "Choose a local database to fill in its details.".into()
                    };
                }
                Ok(DbPayload::Connection(value)) => {
                    app.db.name = value["name"].as_str().unwrap_or("").into();
                    app.db.engine = value["engine"].as_str().unwrap_or("sqlite").into();
                    app.db.host = value["host"].as_str().unwrap_or("").into();
                    app.db.port = value["port"].as_u64().unwrap_or(0).to_string();
                    app.db.port_user_changed = app.db.port != default_port(&app.db.engine);
                    app.db.database = value["database"].as_str().unwrap_or("").into();
                    app.db.selected_database = app
                        .db
                        .database_by_connection
                        .get(&app.db.selected)
                        .cloned()
                        .unwrap_or_else(|| app.db.database.clone());
                    if app.db.engine != "sqlserver" {
                        app.db.database_catalogs.clear();
                        app.db.selected_database.clear();
                    }
                    app.db.file = value["file"].as_str().unwrap_or("").into();
                    app.db.user = value["user"].as_str().unwrap_or("").into();
                    app.db.password = value["password"].as_str().unwrap_or("").into();
                    app.db.connection_string =
                        value["connectionString"].as_str().unwrap_or("").into();
                    app.db.ssl = value["ssl"].as_bool().unwrap_or(false);
                    app.db.read_only = value["readOnly"].as_bool().unwrap_or(false);
                    app.db.auth_windows = value["authWindows"].as_bool().unwrap_or(false);
                    app.db.status = "Connection loaded for editing.".into();
                    return super::run(
                        app,
                        if app.db.engine == "sqlserver" {
                            DbOp::Catalogs
                        } else {
                            DbOp::Explore
                        },
                    );
                }
                Err(error) => {
                    if let Some(
                        op @ (DbOp::Query
                        | DbOp::Explain
                        | DbOp::Preview
                        | DbOp::Explore
                        | DbOp::Catalogs
                        | DbOp::Columns),
                    ) = operation
                    {
                        app.db.document_error = Some((op, error.clone()));
                        app.db.save_active_query();
                    }
                    app.db.status = error;
                }
            }
            iced::Task::none()
        }
    }
}
