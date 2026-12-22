//! Message handling for the database workspace.

use super::{DbMsg, DbOp, DbPayload};
use crate::app::{App, Msg};
use dawsha_db::sql_policy;
use iced::widget::text_editor;
use serde_json::Value;

/// Applies a database screen event or dispatches its background worker.
pub(crate) fn update(app: &mut App, message: DbMsg) -> iced::Task<Msg> {
    match message {
        DbMsg::Load => super::run(app, DbOp::Load),
        DbMsg::Field(field, value) => {
            match field {
                "name" => app.db.name = value,
                "engine" => app.db.engine = value,
                "host" => app.db.host = value,
                "port" => app.db.port = value,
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
        DbMsg::Select(id) => {
            app.db.selected = id;
            super::run(app, DbOp::Edit)
        }
        DbMsg::SetQuery(sql) => {
            app.db.editor = text_editor::Content::with_text(&sql);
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
            app.db.table = table;
            app.db.columns.clear();
            app.db.table_columns.clear();
            app.db.ask_schema_prompt = None;
            super::run(app, DbOp::Columns)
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
                    app.db.write_confirmed = true;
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
                app.db.file = candidate
                    .file
                    .map_or_else(String::new, |path| path.to_string_lossy().into_owned());
                app.db.database.clear();
                app.db.selected.clear();
                app.db.discovery_open = false;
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
        DbMsg::Run(op) => super::run(app, op),
        DbMsg::Finished(result) => {
            app.db.busy = false;
            app.db.write_confirmed = false;
            app.db.query_failed = app.db.active_op == Some(DbOp::Query) && result.result.is_err();
            app.db.active_op = None;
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
                Ok(DbPayload::Explore(schemas, tables)) => {
                    if !schemas.contains(&app.db.schema) {
                        app.db.schema = schemas.first().cloned().unwrap_or_default();
                    }
                    app.db.schemas = schemas;
                    app.db.tables = tables;
                    app.db.status = if app.db.tables.is_empty() {
                        "No tables found.".into()
                    } else {
                        String::new()
                    };
                }
                Ok(DbPayload::Columns {
                    connection,
                    schema,
                    table,
                    columns,
                }) => {
                    if !crate::ask_agent::database_selection_matches(
                        (&app.db.selected, &app.db.schema, &app.db.table),
                        (&connection, &schema, &table),
                    ) {
                        return super::run(app, DbOp::Columns);
                    }
                    app.db.table_columns = columns;
                    app.db.columns = app
                        .db
                        .table_columns
                        .iter()
                        .map(|column| format!("{}  ·  {}", column.name, column.kind))
                        .collect();
                    app.db.ask_schema_prompt = Some(crate::ask_agent::format_database_message(
                        database_engine_label(&app.db.engine),
                        (!app.db.database.is_empty()).then_some(app.db.database.as_str()),
                        (!app.db.schema.is_empty()).then_some(app.db.schema.as_str()),
                        &app.db.table,
                        &app.db
                            .table_columns
                            .iter()
                            .map(|column| {
                                (
                                    column.name.as_str(),
                                    column.kind.as_str(),
                                    column.nullable,
                                    column.primary,
                                )
                            })
                            .collect::<Vec<_>>(),
                    ));
                    app.db.status = if app.db.columns.is_empty() {
                        "No columns found.".into()
                    } else {
                        String::new()
                    };
                    return super::run(app, DbOp::Preview);
                }
                Ok(DbPayload::TableResult {
                    connection,
                    schema,
                    table,
                    result,
                    info,
                }) => {
                    if !crate::ask_agent::database_selection_matches(
                        (&app.db.selected, &app.db.schema, &app.db.table),
                        (&connection, &schema, &table),
                    ) {
                        return super::run(app, DbOp::Columns);
                    }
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
                }
                Ok(DbPayload::Plan(plan)) => {
                    app.db.plan = Some(plan);
                    app.db.result = None;
                    app.db.status = "Execution plan ready.".into();
                }
                Ok(DbPayload::Status(status)) => {
                    app.db.busy = status == "Cancellation requested.";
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
                    app.db.database = value["database"].as_str().unwrap_or("").into();
                    app.db.file = value["file"].as_str().unwrap_or("").into();
                    app.db.user = value["user"].as_str().unwrap_or("").into();
                    app.db.password = value["password"].as_str().unwrap_or("").into();
                    app.db.connection_string =
                        value["connectionString"].as_str().unwrap_or("").into();
                    app.db.ssl = value["ssl"].as_bool().unwrap_or(false);
                    app.db.read_only = value["readOnly"].as_bool().unwrap_or(false);
                    app.db.auth_windows = value["authWindows"].as_bool().unwrap_or(false);
                    app.db.status = "Connection loaded for editing.".into();
                    return super::run(app, DbOp::LoadSaved);
                }
                Err(error) => app.db.status = error,
            }
            iced::Task::none()
        }
    }
}

fn database_engine_label(engine: &str) -> &'static str {
    match engine {
        "postgres" => "PostgreSQL",
        "mysql" => "MySQL",
        "sqlserver" => "SQL Server",
        "mongodb" => "MongoDB",
        _ => "SQLite",
    }
}
