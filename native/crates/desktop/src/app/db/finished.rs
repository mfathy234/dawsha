//! Puts a worker's answer where it belongs, and drops the answers nobody waits for any more.

use super::run::send;
use super::{DbMsg, DbOp, DbPayload, DbResult};
use crate::app::{App, Msg};
use iced::Task;
use serde_json::Value;

/// Applies one answer.
pub(super) fn finished(app: &mut App, result: DbResult) -> Task<Msg> {
    let DbResult {
        op,
        tag,
        outcome,
        failed_change,
    } = result;
    // What was allowed goes with the place it was allowed for.
    match (&op, &outcome) {
        (DbOp::Remove, _) => {
            super::agents::forget_connection(app, &tag.connection);
            super::pick::forget(app, &tag.connection);
        }
        (DbOp::Save(form), Ok(DbPayload::ConnectionSaved(_, saved, moved))) => {
            if *moved {
                super::pick::forget(app, saved);
            }
            super::agents::connection_saved(app, form, saved, *moved);
        }
        _ => {}
    }
    match op {
        DbOp::Preview { .. }
        | DbOp::Query { .. }
        | DbOp::AgentRead { .. }
        | DbOp::Explain { .. }
        | DbOp::Apply { .. } => {
            let waiting = app
                .db
                .docs
                .iter()
                .any(|d| Some(d.id) == tag.doc && d.running == Some(tag.request));
            match tag.doc.filter(|_| waiting) {
                Some(id) => {
                    super::agents::ran(app, id, &op, &outcome, failed_change.is_some());
                    super::arrived::document(app, id, op, outcome, failed_change)
                }
                None => Task::none(),
            }
        }
        DbOp::ReadOnly { on } => read_only_finished(app, &tag, on, outcome),
        DbOp::Explore { .. } | DbOp::Catalogs => {
            if tag.connection != app.db.selected || tag.request != app.db.explore_request {
                return Task::none();
            }
            explorer(app, outcome)
        }
        DbOp::Listing { .. } => {
            super::pick::listed(app, &tag, outcome);
            Task::none()
        }
        DbOp::Columns { table, .. } => {
            if tag.connection == app.db.selected && app.db.expanded.contains(&table) {
                let columns = outcome.and_then(|payload| match payload {
                    DbPayload::Columns(info) => Ok(info),
                    _ => Err("The columns could not be read.".into()),
                });
                app.db.table_columns.insert(table, columns);
            }
            Task::none()
        }
        DbOp::Edit | DbOp::Test(_) | DbOp::Save(_) => form(app, tag.request, outcome),
        DbOp::Load | DbOp::Remove => connections(app, outcome),
        DbOp::LoadSaved | DbOp::SaveQuery { .. } | DbOp::DeleteSaved(_) => {
            if tag.connection == app.db.selected {
                saved(app, &op, outcome);
            }
            Task::none()
        }
        DbOp::LoadHistory | DbOp::ClearHistory => {
            if tag.connection == app.db.selected {
                match outcome {
                    Ok(DbPayload::History(history)) => {
                        app.db.history = history;
                        app.db.history_error = None;
                    }
                    Err(error) => app.db.history_error = Some(error),
                    Ok(_) => {}
                }
            }
            Task::none()
        }
        DbOp::Cancel { .. } => {
            if let (Err(error), Some(doc)) = (outcome, tag.doc.and_then(|id| app.db.doc_mut(id))) {
                doc.note = Some(error);
            }
            Task::none()
        }
        DbOp::Discover => {
            match outcome {
                Ok(DbPayload::Candidates(candidates)) => {
                    app.db.status = if candidates.is_empty() {
                        "No local databases found.".into()
                    } else {
                        String::new()
                    };
                    app.db.candidates = candidates;
                    app.db.discovery_open = true;
                }
                Err(error) => {
                    app.db.status_error = error.clone();
                    app.db.status = error;
                }
                Ok(_) => {}
            }
            Task::none()
        }
    }
}

fn read_only_finished(
    app: &mut App,
    tag: &super::Tag,
    on: bool,
    outcome: Result<DbPayload, String>,
) -> Task<Msg> {
    if tag.connection != app.db.selected {
        return Task::none();
    }
    let list = match outcome {
        Ok(DbPayload::Connections(list)) => list,
        Err(error) => {
            app.db.status_error = error.clone();
            if let Some(doc) = app.db.active_doc_mut() {
                doc.note = Some(error);
            }
            return Task::none();
        }
        Ok(_) => return Task::none(),
    };
    app.db.connections = list;
    let mut reload = Vec::new();
    for doc in app
        .db
        .docs
        .iter_mut()
        .filter(|doc| doc.connection == tag.connection)
    {
        doc.read_only = on;
        if on {
            doc.edits = None;
            doc.previews.clear();
            continue;
        }
        let op = match &doc.kind {
            super::DocKind::Table { schema, table } if doc.running.is_none() => {
                Some(DbOp::Preview {
                    schema: schema.clone(),
                    table: table.clone(),
                })
            }
            _ => None,
        };
        if let Some(op) = op {
            reload.push((doc.id, op));
        }
    }
    Task::batch(reload.into_iter().map(|(id, op)| send(app, op, Some(id))))
}

fn saved(app: &mut App, op: &DbOp, outcome: Result<DbPayload, String>) {
    match outcome {
        Ok(DbPayload::Saved(saved)) => {
            app.db.saved = saved;
            app.db.saved_error = None;
            if let (DbOp::SaveQuery { name, .. }, Some(doc)) = (op, app.db.active_doc_mut()) {
                doc.note = Some(format!("Saved \"{name}\"."));
            }
        }
        Err(error) => {
            if !matches!(op, DbOp::LoadSaved) {
                if let Some(doc) = app.db.active_doc_mut() {
                    doc.note = Some(error.clone());
                }
            }
            app.db.saved_error = Some(error);
        }
        Ok(_) => {}
    }
}

fn form(app: &mut App, request: u64, outcome: Result<DbPayload, String>) -> Task<Msg> {
    if request != app.db.form_request {
        // A save that finished after the dialog closed still has to show in the list.
        if let Ok(DbPayload::ConnectionSaved(list, _, _)) = outcome {
            app.db.connections = list;
        }
        return Task::none();
    }
    app.db.busy = false;
    match outcome {
        Ok(DbPayload::Status(status)) => app.db.status = status,
        Ok(DbPayload::Connection(value)) => fill_form(app, &value),
        Ok(DbPayload::ConnectionSaved(list, saved, _)) => {
            app.db.connections = list;
            app.db.load_error = None;
            app.db.connection_dialog_open = false;
            app.db.status.clear();
            app.db.hold_cells();
            if app.db.pending_changes() == 0 {
                app.db.reset_workspace();
                app.db.selected = saved;
                return open_selected(app);
            }
        }
        Err(error) => {
            app.db.status_error = error.clone();
            app.db.status = error;
        }
        Ok(_) => {}
    }
    Task::none()
}

fn fill_form(app: &mut App, value: &Value) {
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
    let flag = |key: &str| value[key].as_bool().unwrap_or(false);
    let form = &mut app.db.form;
    form.id = text("id");
    form.name = text("name");
    form.engine = text("engine");
    form.host = text("host");
    // A file has no port; "0" would read as another place when the form is saved.
    form.port = value["port"]
        .as_u64()
        .filter(|port| *port > 0)
        .map_or_else(String::new, |port| port.to_string());
    form.port_user_changed = true;
    form.database = text("database");
    form.file = text("file");
    form.user = text("user");
    form.password = text("password");
    form.connection_string = text("connectionString");
    form.connection_string_mode = value["mode"].as_str() == Some("string");
    form.ssl = flag("ssl");
    form.read_only = flag("readOnly");
    form.auth_windows = flag("authWindows");
    super::form::fill_agents(app, value);
}

fn connections(app: &mut App, outcome: Result<DbPayload, String>) -> Task<Msg> {
    let list = match outcome {
        Ok(DbPayload::Connections(list)) => list,
        Err(error) => {
            app.db.loaded = true;
            app.db.load_error = Some(error);
            return Task::none();
        }
        Ok(_) => return Task::none(),
    };
    app.db.loaded = true;
    app.db.load_error = None;
    app.db.connections = list;
    let kept = app.db.connection().is_some();
    if !kept {
        app.db.reset_workspace();
        app.db.selected = app
            .db
            .connections
            .first()
            .and_then(|c| c["id"].as_str())
            .unwrap_or_default()
            .to_owned();
    }
    if app.db.demo.is_some() {
        return demo(app);
    }
    if !kept || (app.db.schemas.is_empty() && !app.db.exploring) {
        return open_selected(app);
    }
    Task::none()
}

/// Reads the schemas and tables of the selected connection.
pub(super) fn open_selected(app: &mut App) -> Task<Msg> {
    if app.db.selected.is_empty() {
        return Task::none();
    }
    if super::pick::per_database(app.db.engine()) && app.db.database_catalogs.is_empty() {
        return send(app, DbOp::Catalogs, None);
    }
    send(
        app,
        DbOp::Explore {
            schema: app.db.schema.clone(),
            filter: app.db.filter.trim().to_owned(),
        },
        None,
    )
}

/// Opens the demo's connection through the message a click on it sends.
pub(super) fn demo(app: &mut App) -> Task<Msg> {
    let Some((name, _)) = app.db.demo.clone() else {
        return Task::none();
    };
    let Some(id) = app
        .db
        .connections
        .iter()
        .find(|c| c["name"].as_str() == Some(name.as_str()))
        .and_then(|c| c["id"].as_str())
        .map(str::to_owned)
    else {
        app.db.demo = None;
        app.status = format!("There is no saved connection named {name}.");
        return open_selected(app);
    };
    if id != app.db.selected {
        return super::messages::update(app, DbMsg::SwitchConnection(id));
    }
    if app.db.schemas.is_empty() {
        return open_selected(app);
    }
    demo_table(app)
}

fn demo_table(app: &mut App) -> Task<Msg> {
    let Some((name, table)) = app.db.demo.clone() else {
        return Task::none();
    };
    if app.db.connection_text("name") != name {
        return Task::none();
    }
    app.db.demo = None;
    match table {
        Some(table) => super::messages::update(app, DbMsg::OpenTable(table, false)),
        None => Task::none(),
    }
}

fn explorer(app: &mut App, outcome: Result<DbPayload, String>) -> Task<Msg> {
    app.db.exploring = false;
    match outcome {
        Ok(DbPayload::Catalogs(catalogs, saved)) => {
            let wanted = app
                .db
                .database_by_connection
                .get(&app.db.selected)
                .cloned()
                .unwrap_or(saved);
            app.db.selected_database = if catalogs.contains(&wanted) {
                wanted
            } else {
                catalogs.first().cloned().unwrap_or_default()
            };
            app.db.database_catalogs = catalogs;
            if app.db.database_catalogs.is_empty() {
                app.db.explorer_error = Some("No accessible databases were found.".into());
                return Task::none();
            }
            open_selected(app)
        }
        Ok(DbPayload::Explore(schemas, schema, tables, more)) => {
            app.db.schemas = schemas;
            app.db.schema = schema;
            app.db.tables = tables;
            app.db.explorer_more = more;
            demo_table(app)
        }
        Err(error) => {
            app.db.demo = None;
            app.db.tables.clear();
            app.db.explorer_more = false;
            app.db.explorer_error = Some(error);
            Task::none()
        }
        Ok(_) => Task::none(),
    }
}
