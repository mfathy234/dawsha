//! Database engine operations for explorer, preview and query requests.

mod metadata;
pub(crate) use metadata::edit_info;

use super::super::{explorer_objects, DbState};
use dawsha_db::{
    connection::ResolvedConnection,
    edit_apply::{Change, EditInfo},
    mongo_client::MongoClient,
    mysql_client::MysqlClient,
    postgres_client::PostgresClient,
    sqlite_client::SqliteClient,
    sqlserver_client::SqlServerClient,
    types::{DbTable, Driver, Engine, QueryResult, RunOptions, SqlEngine},
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

type CancelAction = Arc<dyn Fn() + Send + Sync>;
static ACTIVE_CANCEL: OnceLock<Mutex<Option<(u64, CancelAction)>>> = OnceLock::new();
static NEXT_CANCEL_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn set_cancel(id: u64, action: CancelAction) -> Result<(), String> {
    let slot = ACTIVE_CANCEL.get_or_init(|| Mutex::new(None));
    *slot
        .lock()
        .map_err(|_| "The database cancellation control is unavailable.".to_owned())? =
        Some((id, action));
    Ok(())
}

fn clear_cancel(id: u64) -> Result<(), String> {
    let slot = ACTIVE_CANCEL.get_or_init(|| Mutex::new(None));
    let mut active = slot
        .lock()
        .map_err(|_| "The database cancellation control is unavailable.".to_owned())?;
    if active
        .as_ref()
        .is_some_and(|(active_id, _)| *active_id == id)
    {
        *active = None;
    }
    Ok(())
}

/// Requests cancellation of the database operation currently using a cancellable client.
pub(crate) fn cancel_active() -> bool {
    let Some(slot) = ACTIVE_CANCEL.get() else {
        return false;
    };
    let action = slot
        .lock()
        .ok()
        .and_then(|active| active.as_ref().map(|(_, action)| Arc::clone(action)));
    if let Some(action) = action {
        action();
        true
    } else {
        false
    }
}

pub(super) fn with_driver<T>(
    connection: &ResolvedConnection,
    work: impl FnOnce(&dyn Driver) -> Result<T, String>,
) -> Result<T, String> {
    let id = NEXT_CANCEL_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    match connection.engine {
        Engine::Sqlite => {
            let client = Arc::new(SqliteClient::open(
                Path::new(&connection.file),
                connection.read_only,
            )?);
            let cancel = Arc::clone(&client);
            set_cancel(id, Arc::new(move || cancel.cancel()))?;
            let result = work(client.as_ref());
            clear_cancel(id)?;
            result
        }
        Engine::Postgres => {
            let client = Arc::new(PostgresClient::connect(connection, 10_000)?);
            let cancel = Arc::clone(&client);
            set_cancel(id, Arc::new(move || cancel.cancel()))?;
            let result = work(client.as_ref());
            clear_cancel(id)?;
            result
        }
        Engine::Mysql => {
            let client = Arc::new(MysqlClient::connect(connection, 10_000)?);
            let cancel = Arc::clone(&client);
            set_cancel(id, Arc::new(move || cancel.cancel()))?;
            let result = work(client.as_ref());
            clear_cancel(id)?;
            result
        }
        Engine::SqlServer => {
            let client = Arc::new(SqlServerClient::connect(connection, 10_000)?);
            let cancel = Arc::clone(&client);
            set_cancel(id, Arc::new(move || cancel.cancel()))?;
            let result = work(client.as_ref());
            clear_cancel(id)?;
            result
        }
        Engine::MongoDb => {
            let client = MongoClient::connect_resolved(connection, 10_000)?;
            work(&client)
        }
    }
}

pub(crate) fn explore(
    connection: &ResolvedConnection,
    selected: &str,
    filter: &str,
) -> Result<(Vec<String>, Vec<DbTable>), String> {
    let filter = filter.to_lowercase();
    match connection.engine {
        Engine::Sqlite => {
            let client = SqliteClient::open(Path::new(&connection.file), connection.read_only)?;
            let result = client.query(
                "SELECT name,type FROM sqlite_master WHERE type IN ('table','view') ORDER BY name",
                RunOptions {
                    max_rows: 500,
                    timeout_ms: 10_000,
                    read_only: true,
                },
            )?;
            let tables = explorer_objects(&result, &filter);
            Ok((vec!["main".into()], tables))
        }
        Engine::Postgres => {
            let client = PostgresClient::connect(connection, 10_000)?;
            let schemas = client.schemas()?;
            let schema = schemas
                .iter()
                .find(|schema| schema.as_str() == selected)
                .cloned()
                .or_else(|| schemas.first().cloned())
                .unwrap_or_default();
            let tables = client
                .tables(&schema, "")?
                .tables
                .into_iter()
                .filter(|table| table.name.to_lowercase().contains(&filter))
                .collect();
            Ok((schemas, tables))
        }
        Engine::Mysql => {
            let client = MysqlClient::connect(connection, 10_000)?;
            let schemas = client.schemas()?;
            let schema = if !selected.is_empty() {
                selected.to_owned()
            } else if connection.database.is_empty() {
                schemas.first().cloned().unwrap_or_default()
            } else {
                connection.database.clone()
            };
            let tables = client
                .tables(&schema, "")?
                .tables
                .into_iter()
                .filter(|table| table.name.to_lowercase().contains(&filter))
                .collect();
            Ok((schemas, tables))
        }
        Engine::SqlServer => {
            let client = SqlServerClient::connect(connection, 10_000)?;
            let schemas = client.schemas()?;
            let schema = schemas
                .iter()
                .find(|schema| {
                    schema.as_str() == selected
                        || (selected.is_empty() && schema.as_str() == connection.database)
                })
                .cloned()
                .or_else(|| schemas.first().cloned())
                .unwrap_or_default();
            let tables = client
                .tables(&schema, "")?
                .tables
                .into_iter()
                .filter(|table| table.name.to_lowercase().contains(&filter))
                .collect();
            Ok((schemas, tables))
        }
        Engine::MongoDb => {
            let client = MongoClient::connect_resolved(connection, 10_000)?;
            let schemas = client.schemas()?;
            let database = if !selected.is_empty() {
                selected.to_owned()
            } else if connection.database.is_empty() {
                schemas.first().cloned().unwrap_or_default()
            } else {
                connection.database.clone()
            };
            let tables = client
                .tables(&database, "")?
                .tables
                .into_iter()
                .filter(|table| table.name.to_lowercase().contains(&filter))
                .collect();
            Ok((schemas, tables))
        }
    }
}

pub(crate) fn table_result(
    connection: &ResolvedConnection,
    schema: &str,
    table: &str,
) -> Result<(QueryResult, EditInfo), String> {
    if connection.engine == Engine::MongoDb {
        let client = MongoClient::connect_resolved(connection, 10_000)?;
        let result = client.preview(schema, table, 100, 10_000)?;
        return Ok((
            result,
            EditInfo {
                schema: schema.into(),
                table: table.into(),
                key: Vec::new(),
                columns: Vec::new(),
                reason: Some("MongoDB document editing is not available for this result.".into()),
            },
        ));
    }
    let engine = match connection.engine {
        Engine::Postgres => SqlEngine::Postgres,
        Engine::Mysql => SqlEngine::Mysql,
        Engine::SqlServer => SqlEngine::SqlServer,
        Engine::Sqlite => SqlEngine::Sqlite,
        Engine::MongoDb => return Err("MongoDB does not support SQL table edits.".into()),
    };
    let target = if connection.engine == Engine::Sqlite {
        dawsha_db::edit_apply::quote_ident(engine, table)
    } else {
        format!(
            "{}.{}",
            dawsha_db::edit_apply::quote_ident(engine, schema),
            dawsha_db::edit_apply::quote_ident(engine, table)
        )
    };
    let sql = if connection.engine == Engine::SqlServer {
        format!("SELECT TOP 100 * FROM {target}")
    } else {
        format!("SELECT * FROM {target} LIMIT 100")
    };
    let result = with_driver(connection, |driver| {
        driver.query(
            &sql,
            RunOptions {
                max_rows: 100,
                timeout_ms: 10_000,
                read_only: true,
            },
        )
    })?;
    let info = match connection.engine {
        Engine::Sqlite => SqliteClient::open(Path::new(&connection.file), connection.read_only)?
            .edit_info(table)?,
        Engine::Postgres => {
            PostgresClient::connect(connection, 10_000)?.edit_info(schema, table)?
        }
        Engine::Mysql => MysqlClient::connect(connection, 10_000)?.edit_info(schema, table)?,
        Engine::SqlServer => {
            SqlServerClient::connect(connection, 10_000)?.edit_info(schema, table)?
        }
        Engine::MongoDb => return Err("MongoDB does not support SQL table edits.".into()),
    };
    Ok((result, info))
}

pub(crate) fn apply_cell(
    connection: &ResolvedConnection,
    info: &EditInfo,
    result: &QueryResult,
    row: usize,
    column: &str,
    value: &str,
) -> Result<(), String> {
    if connection.read_only {
        return Err("This connection is read only, so the cell was not saved.".into());
    }
    let values = result.rows.get(row).ok_or_else(|| {
        "The selected row is no longer available. Refresh the table and try again.".to_owned()
    })?;
    let index = |name: &str| {
        result
            .columns
            .iter()
            .position(|candidate| candidate == name)
            .ok_or_else(|| format!("The column {name} is no longer available."))
    };
    let mut key = std::collections::BTreeMap::new();
    for name in &info.key {
        key.insert(name.clone(), values[index(name)?].clone());
    }
    let cell = match serde_json::from_str(value) {
        Ok(parsed) => parsed,
        Err(_) => Value::String(value.to_owned()),
    };
    let mut set = std::collections::BTreeMap::new();
    set.insert(column.to_owned(), cell);
    let changes = [Change::Update { key, set }];
    match connection.engine {
        Engine::Sqlite => SqliteClient::open(Path::new(&connection.file), false)?
            .apply(info, &changes)
            .map(|_| ()),
        Engine::Postgres => PostgresClient::connect(connection, 10_000)?
            .apply(info, &changes)
            .map(|_| ()),
        Engine::Mysql => MysqlClient::connect(connection, 10_000)?
            .apply(info, &changes)
            .map(|_| ()),
        Engine::SqlServer => SqlServerClient::connect(connection, 10_000)?
            .apply(info, &changes)
            .map(|_| ()),
        Engine::MongoDb => Err("MongoDB document editing is not available for this result.".into()),
    }
}

pub(crate) fn test_connection(connection: &ResolvedConnection) -> Result<(), String> {
    if connection.engine == Engine::MongoDb {
        MongoClient::connect_resolved(connection, 10_000)?;
        return Ok(());
    }
    with_driver(connection, |driver| {
        driver
            .query(
                "SELECT 1",
                RunOptions {
                    max_rows: 1,
                    timeout_ms: 10_000,
                    read_only: true,
                },
            )
            .map(|_| ())
    })
}

pub(crate) fn open_saved(state: &DbState, roots: &[PathBuf]) -> Result<ResolvedConnection, String> {
    let store = super::store(&dawsha_supervisor::paths::data_dir());
    let mut value = store
        .get(&state.selected)?
        .ok_or_else(|| "Choose a saved connection first.".to_owned())?;
    if value["engine"].as_str() == Some("sqlserver") && !state.selected_database.is_empty() {
        value["database"] = Value::String(state.selected_database.clone());
    }
    super::resolved(&value, roots)
}

pub(crate) fn databases(state: &DbState, roots: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut base_state = state.clone();
    base_state.selected_database.clear();
    let connection = open_saved(&base_state, roots)?;
    if connection.engine != Engine::SqlServer {
        return Err("Database catalogs are available only for SQL Server connections.".into());
    }
    SqlServerClient::connect(&connection, 10_000)?.databases()
}
