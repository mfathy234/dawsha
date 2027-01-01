//! The reading done for agents off the window's thread, always with the driver's read-only option on.

use super::{Call, Connection, Op};
use crate::app::db::worker;
use crate::app::App;
use dawsha_db::{
    connection::{parse_connection_string, ResolvedConnection},
    types::DbTable,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

/// How many schemas there are, every table with its schema, and whether some were left out.
type Tables = (usize, Vec<(String, DbTable)>, bool);

const SCHEMAS: usize = 8;
/// The longest a list, a description or a table lookup may take altogether.
const DEADLINE: Duration = Duration::from_secs(30);
const TABLES: usize = 300;
const NO_TABLE: &str = "No such table. Read them with db_tables.";

/// A table an agent named, as the database names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub(super) schema: String,
    pub(super) table: String,
}

/// Which connection to read, and as whom.
pub(super) struct From {
    id: String,
    name: String,
    engine: String,
    catalog: String,
    folder: PathBuf,
}

/// The SQL Server database the pane uses for this connection; empty for the saved one.
pub(super) fn catalog(app: &App, id: &str) -> String {
    let chosen = app.db.database_by_connection.get(id).cloned();
    let shown = (app.db.selected == id).then(|| app.db.selected_database.clone());
    shown
        .filter(|name| !name.is_empty())
        .or(chosen)
        .unwrap_or_default()
}

impl From {
    pub(super) fn new(app: &App, call: &Call, connection: &Connection) -> Self {
        Self {
            id: connection.id.clone(),
            name: connection.name.clone(),
            engine: connection.engine.clone(),
            catalog: catalog(app, &connection.id),
            folder: PathBuf::from(&call.folder),
        }
    }

    fn open(&self) -> Result<ResolvedConnection, String> {
        let (_, mut roots) = worker::paths();
        roots.push(self.folder.clone());
        let mut connection = worker::open_saved(&self.id, &self.catalog, &roots)?;
        connection.read_only = true;
        Ok(connection)
    }

    /// The driver's own words can name the server, so they are not passed on.
    fn failed(&self) -> String {
        format!(
            "{} could not be read. The person can open it in the database pane to see why.",
            self.name
        )
    }

    /// Every table with its schema, the usual schema first.
    fn tables(&self, filter: &str) -> Result<Tables, String> {
        let connection = self.open().map_err(|_| self.failed())?;
        let explore =
            |schema: &str| worker::explore(&connection, schema, filter).map_err(|_| self.failed());
        let (schemas, first, tables, more) = explore("")?;
        let mut all: Vec<_> = tables.into_iter().map(|t| (first.clone(), t)).collect();
        for schema in schemas.iter().filter(|s| **s != first).take(SCHEMAS - 1) {
            let (_, schema, tables, _) = explore(schema)?;
            all.extend(tables.into_iter().map(|t| (schema.clone(), t)));
        }
        Ok((schemas.len(), all, more))
    }

    fn resolve(&self, wanted: &str) -> Result<Found, String> {
        if self.is_redis() {
            let connection = self.open().map_err(|_| self.failed())?;
            worker::key_info(&connection, wanted).map_err(|_| self.failed())?;
            return Ok(Found {
                schema: self.catalog.clone(),
                table: wanted.to_owned(),
            });
        }
        let (_, all, _) = self.tables("")?;
        let wanted = wanted.to_lowercase();
        let qualified = all
            .iter()
            .find(|(schema, table)| format!("{schema}.{}", table.name).to_lowercase() == wanted);
        qualified
            .or_else(|| all.iter().find(|(_, t)| t.name.to_lowercase() == wanted))
            .map(|(schema, table)| Found {
                schema: schema.clone(),
                table: table.name.clone(),
            })
            .ok_or_else(|| NO_TABLE.to_string())
    }

    fn list(&self, filter: &str) -> Result<Value, String> {
        let (schemas, all, more) = self.tables(filter)?;
        let cut = more || all.len() > TABLES || schemas > SCHEMAS;
        let tables: Vec<Value> = all
            .into_iter()
            .take(TABLES)
            .map(|(schema, table)| {
                let name = if schemas > 1 {
                    format!("{schema}.{}", table.name)
                } else {
                    table.name
                };
                json!({ "name": name, "kind": table.kind })
            })
            .collect();
        Ok(json!({ "tables": tables, "cut": cut }))
    }

    fn columns(&self, wanted: &str) -> Result<Value, String> {
        let found = self.resolve(wanted)?;
        let connection = self.open().map_err(|_| self.failed())?;
        if self.is_redis() {
            let info = worker::key_info(&connection, &found.table).map_err(|_| self.failed())?;
            return Ok(json!({
                "key": found.table,
                "type": info.kind.name(),
                "ttlSeconds": info.ttl_ms.map(|millis| millis / 1000),
                "length": info.length,
                "columns": redis_columns(&info.kind),
            }));
        }
        let info = worker::edit_info(&connection, &found.schema, &found.table)
            .map_err(|_| self.failed())?;
        let columns: Vec<Value> = info
            .columns
            .iter()
            .take(TABLES)
            .map(|column| {
                json!({ "name": column.name, "type": column.type_name, "nullable": column.nullable })
            })
            .collect();
        Ok(
            json!({ "schema": found.schema, "table": found.table, "columns": columns, "key": info.key }),
        )
    }

    fn is_redis(&self) -> bool {
        self.engine == "redis"
    }
}

fn redis_columns(kind: &dawsha_db::redis_edit::RedisKind) -> Vec<&'static str> {
    match kind {
        dawsha_db::redis_edit::RedisKind::String => vec!["value"],
        dawsha_db::redis_edit::RedisKind::Hash => vec!["field", "value"],
        dawsha_db::redis_edit::RedisKind::List => vec!["index", "value"],
        dawsha_db::redis_edit::RedisKind::Set => vec!["member"],
        dawsha_db::redis_edit::RedisKind::SortedSet => vec!["member", "score"],
        dawsha_db::redis_edit::RedisKind::Stream => vec!["id", "fields"],
        dawsha_db::redis_edit::RedisKind::Other(_) => Vec::new(),
    }
}

pub(super) async fn connections() -> Result<Vec<Value>, String> {
    tokio::task::spawn_blocking(|| worker::store(&worker::paths().0).list())
        .await
        .unwrap_or_else(|_| Err("The database worker stopped.".into()))
}

/// Everything secret about a saved connection, to cut out of what is said about it.
pub(super) fn secrets(id: &str) -> Vec<String> {
    let Ok(Some(record)) = worker::store(&worker::paths().0).get(id) else {
        return Vec::new();
    };
    let text = |key: &str| record[key].as_str().unwrap_or_default().to_owned();
    let mut all: Vec<String> = ["host", "user", "password", "file", "connectionString"]
        .iter()
        .map(|key| text(key))
        .collect();
    let engine = super::place::engine(&text("engine"));
    if let Ok(parsed) = parse_connection_string(engine, &text("connectionString")) {
        all.extend([parsed.host, parsed.user, parsed.password, parsed.file]);
    }
    all.retain(|value| !value.is_empty());
    all
}

/// Runs reading off the window's thread, and stops waiting for it at the deadline.
async fn in_time<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    match tokio::time::timeout(DEADLINE, tokio::task::spawn_blocking(work)).await {
        Ok(done) => done.unwrap_or_else(|_| Err("The database worker stopped.".into())),
        Err(_) => Err("The database took too long to answer.".into()),
    }
}

pub(super) async fn describe(from: From, op: Op) -> Result<Value, String> {
    in_time(move || match op {
        Op::Tables { filter } => from.list(&filter),
        Op::Describe { table } => from.columns(&table),
        _ => Err(super::HOW.into()),
    })
    .await
}

pub(super) async fn find(from: From, table: String) -> Result<Found, String> {
    in_time(move || from.resolve(&table)).await
}
