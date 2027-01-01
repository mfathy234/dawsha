//! Database validation and engine operations used by background tasks.

mod driver;
pub(crate) use driver::key_info;
pub(super) use driver::{
    apply, cancel, databases, edit_info, explore, open_saved, table_result, test_connection,
};

use super::ConnectionForm;
use dawsha_db::{
    connection::{resolve_connection, ConnectionInput, ResolvedConnection},
    connection_store::ConnectionStore,
    edit_apply::EditInfo,
    query_history::QueryHistory,
    query_store::SavedQueries,
    sql_policy,
    types::{Engine, QueryResult, RunOptions},
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(super) fn paths() -> (PathBuf, Vec<PathBuf>) {
    let data = dawsha_supervisor::paths::data_dir();
    let roots = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .into_iter()
        .chain(std::env::current_dir().ok())
        .collect();
    (data, roots)
}

fn safe_resolve(input: &ConnectionInput, roots: &[PathBuf]) -> Result<ResolvedConnection, String> {
    let roots: Vec<_> = roots
        .iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect();
    if input.engine != Engine::Sqlite {
        return resolve_connection(input, &roots);
    }
    let path = PathBuf::from(&input.file);
    if !path.is_absolute() {
        return Err(crate::system_words::on(
            "Use the full path of the database file, such as C:\\Data\\store.db.",
            "Use the full path of the database file, such as /Users/me/store.db.",
        )
        .into());
    }
    let canonical = match path.canonicalize() {
        Ok(path) => path,
        Err(_) => {
            let parent = path
                .parent()
                .ok_or_else(|| "The database file path is invalid.".to_owned())?;
            let name = path
                .file_name()
                .ok_or_else(|| "The database file path is invalid.".to_owned())?;
            parent
                .canonicalize()
                .map_err(|_| "The database file folder could not be opened.".to_owned())?
                .join(name)
        }
    };
    if !roots.iter().any(|root| canonical.starts_with(root)) {
        return Err("The SQLite database file must be inside an allowed folder.".into());
    }
    let mut checked = input.clone();
    checked.file = canonical.to_string_lossy().into_owned();
    resolve_connection(&checked, &roots)
}

pub(super) fn store(data: &Path) -> ConnectionStore<crate::secrets::WindowsSecretStore> {
    ConnectionStore::new(
        data.join("db-connections.json"),
        crate::secrets::WindowsSecretStore::new(data.join("secrets")),
    )
}

fn input(form: &ConnectionForm) -> Result<ConnectionInput, String> {
    let engine = match form.engine.as_str() {
        "postgres" => Engine::Postgres,
        "mysql" => Engine::Mysql,
        "sqlserver" => Engine::SqlServer,
        "mongodb" => Engine::MongoDb,
        "redis" => Engine::Redis,
        "sqlite" => Engine::Sqlite,
        _ => return Err("Choose SQLite, PostgreSQL, MySQL, SQL Server, MongoDB or Redis.".into()),
    };
    let port = if engine == Engine::Sqlite {
        0
    } else {
        form.port
            .parse::<u16>()
            .map_err(|_| "The port must be a number from 1 to 65535.".to_owned())?
    };
    Ok(ConnectionInput {
        name: form.name.clone(),
        engine,
        mode_string: form.connection_string_mode && !form.connection_string.trim().is_empty(),
        host: form.host.clone(),
        port,
        database: form.database.clone(),
        file: form.file.clone(),
        user: form.user.clone(),
        password: form.password.clone(),
        ssl: form.ssl,
        read_only: form.read_only,
        connection_string: form.connection_string.clone(),
        auth_windows: form.auth_windows,
    })
}

/// The record the store saves for the dialog's values.
pub(super) fn saved_record(form: &ConnectionForm) -> Value {
    let string_mode = form.connection_string_mode && !form.connection_string.is_empty();
    json!({"id":form.id,"name":form.name,"engine":form.engine,"host":form.host,"port":form.port.parse::<u16>().ok(),"database":form.database,"file":form.file,"user":form.user,"password":form.password,"connectionString":if string_mode { form.connection_string.as_str() } else { "" },"mode":if string_mode {"string"} else {"details"},"readOnly":form.read_only,"ssl":form.ssl,"authWindows":form.auth_windows,"agents":form.agents.record()})
}

pub(super) fn resolved(value: &Value, roots: &[PathBuf]) -> Result<ResolvedConnection, String> {
    let engine = match value["engine"].as_str().unwrap_or("sqlite") {
        "postgres" => Engine::Postgres,
        "mysql" => Engine::Mysql,
        "sqlserver" => Engine::SqlServer,
        "mongodb" => Engine::MongoDb,
        "redis" => Engine::Redis,
        "sqlite" => Engine::Sqlite,
        _ => return Err("The saved connection has an unsupported database engine.".into()),
    };
    let input = ConnectionInput {
        name: value["name"].as_str().unwrap_or("").into(),
        engine,
        mode_string: value["mode"].as_str() == Some("string"),
        host: value["host"].as_str().unwrap_or("").into(),
        port: value["port"]
            .as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .unwrap_or(0),
        database: value["database"].as_str().unwrap_or("").into(),
        file: value["file"].as_str().unwrap_or("").into(),
        user: value["user"].as_str().unwrap_or("").into(),
        password: value["password"].as_str().unwrap_or("").into(),
        ssl: value["ssl"].as_bool().unwrap_or(false),
        read_only: value["readOnly"].as_bool().unwrap_or(false),
        connection_string: value["connectionString"].as_str().unwrap_or("").into(),
        auth_windows: value["authWindows"].as_bool().unwrap_or(false),
    };
    safe_resolve(&input, roots)
}

pub(super) fn saved_queries(data: &Path) -> SavedQueries<crate::secrets::WindowsSecretStore> {
    SavedQueries::encrypted(
        data.join("db-saved-queries.json"),
        crate::secrets::WindowsSecretStore::new(data.join("secrets")),
    )
}
pub(super) fn query_history(data: &Path) -> QueryHistory {
    QueryHistory::encrypted(
        data.join("db-query-history.json"),
        crate::secrets::WindowsSecretStore::new(data.join("secrets")),
    )
}
/// Checks the dialog's values the way a saved connection is checked.
pub(super) fn check_form(
    form: &ConnectionForm,
    roots: &[PathBuf],
) -> Result<ResolvedConnection, String> {
    safe_resolve(&input(form)?, roots)
}

pub(crate) fn redis_preview(
    connection: &ResolvedConnection,
    key: &str,
) -> Result<
    (
        QueryResult,
        Option<EditInfo>,
        dawsha_db::redis_edit::RedisKeyInfo,
    ),
    String,
> {
    let client = dawsha_db::redis_client::RedisClient::connect(connection, 10_000)?;
    let (result, info) = client.preview(key, 500)?;
    let edits = Some(client.edit_info(key).unwrap_or_else(|reason| EditInfo {
        schema: connection.database.clone(),
        table: key.to_owned(),
        key: Vec::new(),
        columns: Vec::new(),
        reason: Some(reason),
    }));
    Ok((result, edits, info))
}
pub(super) fn explain(
    connection: &ResolvedConnection,
    sql: &str,
    request: u64,
) -> Result<QueryResult, String> {
    // Each driver writes its own EXPLAIN and refuses one that is already written.
    driver::with_driver(connection, request, |driver| driver.explain(sql))
}
pub(super) fn run_query(
    connection: &ResolvedConnection,
    sql: &str,
    confirmed_write: bool,
    request: u64,
    refused: &std::sync::atomic::AtomicUsize,
) -> Result<QueryResult, String> {
    if sql_policy::is_write_statement(connection.engine, sql) {
        if connection.read_only {
            return Err("This connection is read only, so this statement was not run.".into());
        }
        if !confirmed_write {
            return Err("This statement changes data and needs confirmation.".into());
        }
    }
    driver::with_driver(connection, request, |driver| {
        let result = driver.query(
            sql,
            RunOptions {
                max_rows: 1000,
                timeout_ms: 30_000,
                read_only: connection.read_only,
            },
        );
        if result.is_err() {
            refused.store(1, std::sync::atomic::Ordering::SeqCst);
        }
        result
    })
}

/// The table a query's rows came from, when they may be edited.
pub(super) fn source_info(
    connection: &ResolvedConnection,
    sql: &str,
    result: &QueryResult,
) -> Option<EditInfo> {
    if connection.read_only || !sql_policy::is_single_table_select(sql) {
        return None;
    }
    let origin = result.origin.as_ref()?;
    // A table whose structure cannot be read is said so on the document.
    edit_info(connection, &origin.schema, &origin.table).ok()
}
