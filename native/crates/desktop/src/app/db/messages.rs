//! Message handling for the database workspace.

use super::{DbMsg, DbOp, DbPayload};
use crate::app::{App, Msg};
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
                    app.db.selected = id;
                    return super::run(app, DbOp::Remove);
                }
            }
            iced::Task::none()
        }
        DbMsg::Edit(action) => {
            app.db.editor.perform(action);
            iced::Task::none()
        }
        DbMsg::Run(op) => super::run(app, op),
        DbMsg::Finished(result) => {
            app.db.busy = false;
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
                    app.db.result = Some(query);
                    app.db.status = "Query completed.".into();
                }
                Ok(DbPayload::Status(status)) => {
                    app.db.busy = status == "Cancellation requested.";
                    app.db.status = status;
                }
                Ok(DbPayload::Saved(saved)) => {
                    app.db.saved = saved;
                    app.db.status = "Query saved.".into();
                    return super::run(app, DbOp::LoadHistory);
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
