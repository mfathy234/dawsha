//! Database engine operations for explorer, preview and query requests.

mod metadata;
mod redis;
pub(crate) use metadata::edit_info;
pub(crate) use redis::key_info;

use super::super::explorer_objects;
use dawsha_db::{
    connection::ResolvedConnection,
    edit_apply::{Change, EditInfo},
    mongo_client::MongoClient,
    mysql_client::MysqlClient,
    postgres_client::PostgresClient,
    redis_client::RedisClient,
    sqlite_client::SqliteClient,
    sqlserver_client::SqlServerClient,
    types::{DbTable, Driver, Engine, QueryResult, RunOptions, SqlEngine},
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{atomic::AtomicUsize, Arc, Mutex, OnceLock};

/// Rows a table tab loads.
const BROWSE_ROWS: usize = 500;

type CancelAction = Arc<dyn Fn() + Send + Sync>;
/// The way to stop each running request.
static CANCELS: OnceLock<Mutex<HashMap<u64, CancelAction>>> = OnceLock::new();

fn cancels() -> Result<std::sync::MutexGuard<'static, HashMap<u64, CancelAction>>, String> {
    CANCELS
        .get_or_init(Mutex::default)
        .lock()
        .map_err(|_| "The database cancellation control is unavailable.".to_owned())
}

/// The work is over by now, so this must not turn its outcome into an error.
fn forget_cancel(id: u64) {
    if let Ok(mut all) = cancels() {
        all.remove(&id);
    }
}

/// Stops one request's statement, if its client can be stopped.
pub(crate) fn cancel(request: u64) -> bool {
    let action = cancels().ok().and_then(|all| all.get(&request).cloned());
    match action {
        Some(action) => {
            action();
            true
        }
        None => false,
    }
}

pub(super) fn with_driver<T>(
    connection: &ResolvedConnection,
    id: u64,
    work: impl FnOnce(&dyn Driver) -> Result<T, String>,
) -> Result<T, String> {
    match connection.engine {
        Engine::Sqlite => {
            let client = Arc::new(SqliteClient::open(
                Path::new(&connection.file),
                connection.read_only,
            )?);
            let cancel = Arc::clone(&client);
            cancels()?.insert(id, Arc::new(move || cancel.cancel()));
            let result = work(client.as_ref());
            forget_cancel(id);
            result
        }
        Engine::Postgres => {
            let client = Arc::new(PostgresClient::connect(connection, 10_000)?);
            let cancel = Arc::clone(&client);
            cancels()?.insert(id, Arc::new(move || cancel.cancel()));
            let result = work(client.as_ref());
            forget_cancel(id);
            result
        }
        Engine::Mysql => {
            let client = Arc::new(MysqlClient::connect(connection, 10_000)?);
            let cancel = Arc::clone(&client);
            cancels()?.insert(id, Arc::new(move || cancel.cancel()));
            let result = work(client.as_ref());
            forget_cancel(id);
            result
        }
        Engine::SqlServer => {
            let client = Arc::new(SqlServerClient::connect(connection, 10_000)?);
            let cancel = Arc::clone(&client);
            cancels()?.insert(id, Arc::new(move || cancel.cancel()));
            let result = work(client.as_ref());
            forget_cancel(id);
            result
        }
        Engine::MongoDb => {
            let client = MongoClient::connect_resolved(connection, 10_000)?;
            work(&client)
        }
        Engine::Redis => {
            let client = RedisClient::connect(connection, 10_000)?;
            work(&client)
        }
    }
}

/// The schema to show: the one already chosen, else the usual default, else the first.
fn preferred(schemas: &[String], selected: &str, database: &str) -> String {
    let named = |wanted: &dyn Fn(&str) -> bool| schemas.iter().find(|s| wanted(s)).cloned();
    named(&|s| s == selected)
        .or_else(|| named(&|s| matches!(s, "public" | "dbo" | "main") || s == database))
        .or_else(|| schemas.first().cloned())
        .unwrap_or_default()
}

fn redis_name(connection: &ResolvedConnection) -> String {
    let database = connection.database.parse::<u16>().unwrap_or_default();
    format!("db{database}")
}

pub(crate) fn explore(
    connection: &ResolvedConnection,
    selected: &str,
    filter: &str,
) -> Result<(Vec<String>, String, Vec<DbTable>, bool), String> {
    let filter = if connection.engine == Engine::Redis {
        filter.to_owned()
    } else {
        filter.to_lowercase()
    };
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
            Ok((vec!["main".into()], "main".into(), tables, false))
        }
        Engine::Postgres => {
            let client = PostgresClient::connect(connection, 10_000)?;
            let schemas = client.schemas()?;
            let schema = preferred(&schemas, selected, &connection.database);
            let tables = client
                .tables(&schema, "")?
                .tables
                .into_iter()
                .filter(|table| table.name.to_lowercase().contains(&filter))
                .collect();
            Ok((schemas, schema, tables, false))
        }
        Engine::Mysql => {
            let client = MysqlClient::connect(connection, 10_000)?;
            let schemas = client.schemas()?;
            let schema = preferred(&schemas, selected, &connection.database);
            let tables = client
                .tables(&schema, "")?
                .tables
                .into_iter()
                .filter(|table| table.name.to_lowercase().contains(&filter))
                .collect();
            Ok((schemas, schema, tables, false))
        }
        Engine::SqlServer => {
            let client = SqlServerClient::connect(connection, 10_000)?;
            let schemas = client.schemas()?;
            let schema = preferred(&schemas, selected, &connection.database);
            let tables = client
                .tables(&schema, "")?
                .tables
                .into_iter()
                .filter(|table| table.name.to_lowercase().contains(&filter))
                .collect();
            Ok((schemas, schema, tables, false))
        }
        Engine::MongoDb => {
            let client = MongoClient::connect_resolved(connection, 10_000)?;
            let schemas = client.schemas()?;
            let database = preferred(&schemas, selected, &connection.database);
            let tables = client
                .tables(&database, "")?
                .tables
                .into_iter()
                .filter(|table| table.name.to_lowercase().contains(&filter))
                .collect();
            Ok((schemas, database, tables, false))
        }
        Engine::Redis => {
            let client = RedisClient::connect(connection, 10_000)?;
            let database = redis_name(connection);
            let listing = client.keys(&filter, BROWSE_ROWS)?;
            Ok((
                vec![database.clone()],
                database,
                listing.tables,
                listing.more,
            ))
        }
    }
}

pub(crate) fn table_result(
    connection: &ResolvedConnection,
    schema: &str,
    table: &str,
    request: u64,
) -> Result<(QueryResult, Option<EditInfo>), String> {
    if connection.engine == Engine::MongoDb {
        let client = MongoClient::connect_resolved(connection, 10_000)?;
        let result = client.preview(schema, table, BROWSE_ROWS, 10_000)?;
        return Ok((result, None));
    }
    let engine = match connection.engine {
        Engine::Postgres => SqlEngine::Postgres,
        Engine::Mysql => SqlEngine::Mysql,
        Engine::SqlServer => SqlEngine::SqlServer,
        Engine::Sqlite => SqlEngine::Sqlite,
        Engine::MongoDb => return Err("MongoDB does not support SQL table edits.".into()),
        Engine::Redis => return Err("Redis keys do not use SQL table edits.".into()),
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
        format!("SELECT TOP {BROWSE_ROWS} * FROM {target}")
    } else {
        format!("SELECT * FROM {target} LIMIT {BROWSE_ROWS}")
    };
    let result = with_driver(connection, request, |driver| {
        driver.query(
            &sql,
            RunOptions {
                max_rows: BROWSE_ROWS,
                timeout_ms: 10_000,
                read_only: true,
            },
        )
    })?;
    let info = edit_info(connection, schema, table)?;
    Ok((result, Some(info)))
}

/// Saves the pending changes in one transaction; `failed` marks the change the server refused.
pub(crate) fn apply(
    connection: &ResolvedConnection,
    info: &EditInfo,
    changes: &[Change],
    failed: &Arc<AtomicUsize>,
) -> Result<usize, String> {
    if connection.read_only {
        return Err("This connection is read only, so nothing was saved.".into());
    }
    match connection.engine {
        Engine::Sqlite => SqliteClient::open(Path::new(&connection.file), false)?
            .apply_marking(info, changes, failed),
        Engine::Postgres => {
            PostgresClient::connect(connection, 10_000)?.apply_marking(info, changes, failed)
        }
        Engine::Mysql => {
            MysqlClient::connect(connection, 10_000)?.apply_marking(info, changes, failed)
        }
        Engine::SqlServer => {
            SqlServerClient::connect(connection, 10_000)?.apply_marking(info, changes, failed)
        }
        Engine::MongoDb => Err("MongoDB documents are read only here.".into()),
        Engine::Redis => {
            RedisClient::connect(connection, 10_000)?.apply_marking(info, changes, failed)
        }
    }
}

pub(crate) fn test_connection(connection: &ResolvedConnection, request: u64) -> Result<(), String> {
    if connection.engine == Engine::Redis {
        return with_driver(connection, request, |driver| {
            driver
                .query(
                    "PING",
                    RunOptions {
                        max_rows: 1,
                        timeout_ms: 10_000,
                        read_only: true,
                    },
                )
                .map(|_| ())
        });
    }
    if connection.engine == Engine::MongoDb {
        MongoClient::connect_resolved(connection, 10_000)?;
        return Ok(());
    }
    with_driver(connection, request, |driver| {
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

pub(crate) fn open_saved(
    id: &str,
    catalog: &str,
    roots: &[PathBuf],
) -> Result<ResolvedConnection, String> {
    let store = super::store(&dawsha_supervisor::paths::data_dir());
    let value = store
        .get(id)?
        .ok_or_else(|| "Choose a saved connection first.".to_owned())?;
    let mut connection = super::resolved(&value, roots)?;
    // Set after the details are read, so it also holds for a connection string.
    if matches!(connection.engine, Engine::SqlServer | Engine::Postgres) && !catalog.is_empty() {
        connection.database = catalog.to_owned();
    } else if connection.engine == Engine::Redis {
        connection.database = catalog
            .strip_prefix("db")
            .unwrap_or(&connection.database)
            .to_owned();
    }
    Ok(connection)
}

/// The databases of a saved server, and the one its details name.
pub(crate) fn databases(id: &str, roots: &[PathBuf]) -> Result<(Vec<String>, String), String> {
    let connection = open_saved(id, "", roots)?;
    let names = match connection.engine {
        Engine::SqlServer => SqlServerClient::connect(&connection, 10_000)?.databases()?,
        Engine::Postgres => {
            let client = PostgresClient::connect(&connection, 10_000)?;
            // It answered, so the saved database can be used even where the list cannot be read.
            let mut names = client.databases().unwrap_or_default();
            if !names.contains(&connection.database) {
                names.insert(0, connection.database.clone());
            }
            names
        }
        Engine::Mysql => MysqlClient::connect(&connection, 10_000)?.schemas()?,
        Engine::MongoDb => MongoClient::connect_resolved(&connection, 10_000)?.schemas()?,
        Engine::Redis => RedisClient::connect(&connection, 10_000)?.databases()?,
        Engine::Sqlite => return Err("A SQLite file is one database.".into()),
    };
    let saved = if connection.engine == Engine::Redis {
        redis_name(&connection)
    } else {
        connection.database
    };
    Ok((names, saved))
}
