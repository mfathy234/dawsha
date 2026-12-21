//! Worker orchestration for saved connections, queries and table edits.

use super::worker;
use super::{DbMsg, DbOp, DbPayload, DbResult, DbState};
use crate::app::{App, Msg};
use dawsha_db::query_history::HistoryEntry;
use iced::Task;

fn perform(op: DbOp, state: DbState) -> DbResult {
    let (data, roots) = worker::paths();
    let store = worker::load_connection_store(&data);
    let result = (|| -> Result<DbPayload, String> {
        match op {
            DbOp::Load => Ok(DbPayload::Connections(store.list()?)),
            DbOp::Edit => store
                .get(&state.selected)?
                .map(DbPayload::Connection)
                .ok_or_else(|| "Choose a saved connection first.".to_owned()),
            DbOp::Save => {
                let connection = worker::write_test(&state, &roots)?;
                let _ = connection;
                store.save(&worker::saved_record(&state))?;
                Ok(DbPayload::Connections(store.list()?))
            }
            DbOp::Remove => {
                store.remove(&state.selected)?;
                Ok(DbPayload::Connections(store.list()?))
            }
            DbOp::Test => {
                let connection = worker::write_test(&state, &roots)?;
                worker::test_connection(&connection)?;
                let engine = match connection.engine {
                    dawsha_db::types::Engine::Postgres => "PostgreSQL",
                    dawsha_db::types::Engine::Mysql => "MySQL",
                    dawsha_db::types::Engine::SqlServer => "SQL Server",
                    dawsha_db::types::Engine::Sqlite => "SQLite",
                    dawsha_db::types::Engine::MongoDb => "MongoDB",
                };
                Ok(DbPayload::Status(format!("Connection works · {engine}")))
            }
            DbOp::Explore => {
                let connection = worker::open_saved(&state, &roots)?;
                let (schemas, tables) = worker::explore(&connection, &state.schema, &state.filter)?;
                Ok(DbPayload::Explore(schemas, tables))
            }
            DbOp::Columns => {
                let connection = worker::open_saved(&state, &roots)?;
                Ok(DbPayload::Columns(worker::edit_info(
                    &connection,
                    &state.schema,
                    &state.table,
                )?))
            }
            DbOp::Preview => {
                let connection = worker::open_saved(&state, &roots)?;
                let (result, info) =
                    worker::table_result(&connection, &state.schema, &state.table)?;
                Ok(DbPayload::TableResult(result, info))
            }
            DbOp::SaveCell => {
                let connection = worker::open_saved(&state, &roots)?;
                let info = state.edit_info.as_ref().ok_or_else(|| {
                    "This result does not have editable table metadata.".to_owned()
                })?;
                let result = state
                    .result
                    .as_ref()
                    .ok_or_else(|| "The table result is no longer available.".to_owned())?;
                let row = state
                    .edit_row
                    .ok_or_else(|| "Select a cell to edit first.".to_owned())?;
                worker::apply_cell(
                    &connection,
                    info,
                    result,
                    row,
                    &state.edit_column,
                    &state.edit_value,
                )?;
                let (result, info) =
                    worker::table_result(&connection, &state.schema, &state.table)?;
                Ok(DbPayload::TableResult(result, info))
            }
            DbOp::Query | DbOp::Explain | DbOp::Cancel => {
                if op == DbOp::Cancel {
                    return if worker::cancel_active() {
                        Ok(DbPayload::Status("Cancellation requested.".into()))
                    } else {
                        Err("No database query is running.".into())
                    };
                }
                let connection = worker::open_saved(&state, &roots)?;
                let sql = state.editor.text();
                let result = if op == DbOp::Explain {
                    worker::explain(&connection, &sql)?
                } else {
                    worker::run_query(&connection, &sql)?
                };
                worker::query_history(&data).add(HistoryEntry::new(
                    &state.selected,
                    sql,
                    0,
                    result.ms,
                    result.row_count,
                ))?;
                Ok(DbPayload::Query(result))
            }
            DbOp::SaveQuery => {
                let saved = worker::saved_queries(&data);
                saved.save(
                    &state.selected,
                    &state.query_name,
                    &state.editor.text(),
                    None,
                    0,
                )?;
                Ok(DbPayload::Saved(
                    saved
                        .list(&state.selected)?
                        .into_iter()
                        .map(|query| (query.name, query.sql))
                        .collect(),
                ))
            }
            DbOp::LoadSaved => {
                let saved = worker::saved_queries(&data);
                Ok(DbPayload::Saved(
                    saved
                        .list(&state.selected)?
                        .into_iter()
                        .map(|query| (query.name, query.sql))
                        .collect(),
                ))
            }
            DbOp::LoadHistory => Ok(DbPayload::History(
                worker::query_history(&data)
                    .list(&state.selected)?
                    .into_iter()
                    .take(30)
                    .map(|entry| entry.sql)
                    .collect(),
            )),
        }
    })();
    DbResult { result }
}

/// Starts a database request on Iced's worker executor.
pub(crate) fn run(app: &mut App, op: DbOp) -> Task<Msg> {
    if app.db.busy && op != DbOp::Cancel {
        return Task::none();
    }
    app.db.busy = true;
    let state = app.db.clone();
    Task::perform(
        async move {
            match tokio::task::spawn_blocking(move || perform(op, state)).await {
                Ok(result) => result,
                Err(_) => DbResult {
                    result: Err("The database worker stopped before the request finished.".into()),
                },
            }
        },
        |result| Msg::Databases(DbMsg::Finished(result)),
    )
}
