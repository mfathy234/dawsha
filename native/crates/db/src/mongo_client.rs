//! MongoDB collection browser using the driver's synchronous API.
use crate::{
    connection::ResolvedConnection,
    types::{
        DbCell, DbColumn, DbTable, DbTableList, Driver, Engine, QueryResult, RunOptions,
        MAX_NODE_ITEMS, MAX_RESULT_ROWS,
    },
};
use mongodb::{
    bson::{Bson, Document},
    options::{ClientOptions, FindOptions, Tls, TlsOptions},
    sync::Client,
};
use serde_json::Value;
use std::{collections::HashSet, time::Instant};

const SYSTEM_DATABASES: &[&str] = &["admin", "local", "config"];

/// Connected MongoDB collection browser. MongoDB connections do not execute SQL or edit rows.
pub struct MongoClient {
    client: Client,
    database: String,
}

impl MongoClient {
    /// Opens MongoDB with Dawsha 1 compatible URI handling and connection timeouts.
    pub fn connect(
        connection_string: &str,
        database: &str,
        _timeout_ms: u64,
        ssl: bool,
    ) -> Result<Self, String> {
        if connection_string.is_empty() {
            return Err("Enter a MongoDB connection string.".into());
        }
        let mut options = ClientOptions::parse(connection_string)
            .run()
            .map_err(|e| e.to_string())?;
        options.connect_timeout = Some(std::time::Duration::from_secs(5));
        options.server_selection_timeout = Some(std::time::Duration::from_secs(5));
        options.app_name = Some("Dawsha".into());
        if ssl {
            options.tls = Some(Tls::Enabled(TlsOptions::default()));
        }
        let client = Client::with_options(options).map_err(|e| e.to_string())?;
        client
            .database(if database.is_empty() {
                "admin"
            } else {
                database
            })
            .run_command(mongodb::bson::doc! { "ping": 1 })
            .run()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            client,
            database: database.into(),
        })
    }

    /// Builds a MongoDB URI from resolved fields, preserving a pasted connection string.
    pub fn connect_resolved(
        connection: &ResolvedConnection,
        timeout_ms: u64,
    ) -> Result<Self, String> {
        if connection.engine != Engine::MongoDb {
            return Err("This connection is not MongoDB.".into());
        }
        let uri = if connection.connection_string.is_empty() {
            let auth = if connection.user.is_empty() {
                String::new()
            } else {
                format!(
                    "{}:{}@",
                    encode(&connection.user),
                    encode(&connection.password)
                )
            };
            let host = if connection.host.contains(':') && !connection.host.starts_with('[') {
                format!("[{}]", connection.host)
            } else {
                connection.host.clone()
            };
            format!(
                "mongodb://{auth}{host}:{}/{}",
                connection.port,
                encode(&connection.database)
            )
        } else {
            connection.connection_string.clone()
        };
        Self::connect(&uri, &connection.database, timeout_ms, connection.ssl)
    }

    /// Lists available non-system databases, or the saved database when one is selected.
    pub fn schemas(&self) -> Result<Vec<String>, String> {
        if !self.database.is_empty() {
            return Ok(vec![self.database.clone()]);
        }
        let mut names = self
            .client
            .list_database_names()
            .run()
            .map_err(|e| e.to_string())?;
        names.retain(|name| !SYSTEM_DATABASES.contains(&name.as_str()));
        names.sort();
        Ok(names)
    }

    /// Lists matching collections, capped to the explorer limit.
    pub fn tables(&self, schema: &str, filter: &str) -> Result<DbTableList, String> {
        let mut names = self
            .client
            .database(schema)
            .list_collection_names()
            .run()
            .map_err(|e| e.to_string())?;
        names.retain(|name| name.to_lowercase().contains(&filter.to_lowercase()));
        names.sort();
        let more = names.len() > MAX_NODE_ITEMS;
        Ok(DbTableList {
            tables: names
                .into_iter()
                .take(MAX_NODE_ITEMS)
                .map(|name| DbTable {
                    name,
                    kind: "collection".into(),
                })
                .collect(),
            more,
        })
    }

    /// Lists the first document's top-level fields, with `_id` marked as the row key.
    pub fn columns(&self, schema: &str, collection: &str) -> Result<Vec<DbColumn>, String> {
        let document = self
            .client
            .database(schema)
            .collection::<Document>(collection)
            .find_one(mongodb::bson::Document::new())
            .run()
            .map_err(|e| e.to_string())?;
        Ok(document
            .unwrap_or_default()
            .iter()
            .take(200)
            .map(|(name, value)| DbColumn {
                name: name.clone(),
                kind: bson_kind(value),
                nullable: true,
                primary: name == "_id",
            })
            .collect())
    }

    /// Finds bounded documents and flattens their top-level fields into rows.
    pub fn preview(
        &self,
        schema: &str,
        collection: &str,
        limit: usize,
        timeout_ms: u64,
    ) -> Result<QueryResult, String> {
        let started = Instant::now();
        let cap = limit.clamp(1, MAX_RESULT_ROWS);
        let docs = self
            .client
            .database(schema)
            .collection::<Document>(collection)
            .find(mongodb::bson::Document::new())
            .with_options(
                FindOptions::builder()
                    .limit(i64::try_from(cap.saturating_add(1)).unwrap_or(1001))
                    .max_time(std::time::Duration::from_millis(timeout_ms))
                    .build(),
            )
            .run()
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(documents_to_result(
            docs,
            cap,
            started.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
        ))
    }
}

impl Driver for MongoClient {
    fn query(&self, _sql: &str, _options: RunOptions) -> Result<QueryResult, String> {
        Err("MongoDB connections use the collection browser; SQL does not apply.".into())
    }
    fn explain(&self, _sql: &str) -> Result<QueryResult, String> {
        Err("Execution plans are available for SQL connections.".into())
    }
    fn close(&self) -> Result<(), String> {
        self.client.clone().shutdown().run();
        Ok(())
    }
}

/// Converts bounded BSON documents into the same top-level field grid Dawsha 1 displays.
pub fn documents_to_result(docs: Vec<Document>, limit: usize, ms: u64) -> QueryResult {
    let cap = limit.clamp(1, MAX_RESULT_ROWS);
    let truncated = docs.len() > cap;
    let mut columns = Vec::new();
    let mut seen = HashSet::new();
    for doc in docs.iter().take(cap) {
        for key in doc.keys() {
            if columns.len() >= 200 {
                break;
            }
            if seen.insert(key.clone()) {
                columns.push(key.clone());
            }
        }
    }
    let rows = docs
        .iter()
        .take(cap)
        .map(|doc| {
            columns
                .iter()
                .map(|key| doc.get(key).map(bson_value).unwrap_or(Value::Null))
                .collect()
        })
        .collect::<Vec<Vec<_>>>();
    QueryResult {
        origin: None,
        columns,
        row_count: rows.len(),
        rows,
        truncated,
        ms,
        affected: None,
    }
}

fn bson_kind(value: &Bson) -> String {
    match value {
        Bson::Null => "null",
        Bson::Array(_) => "array",
        Bson::Document(_) => "object",
        Bson::Boolean(_) => "boolean",
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => "number",
        _ => "string",
    }
    .into()
}

fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn bson_value(value: &Bson) -> DbCell {
    let out = match value {
        Bson::Null => Value::Null,
        Bson::Boolean(v) => Value::Bool(*v),
        Bson::Int32(v) => Value::from(*v),
        Bson::Int64(v) => Value::from(*v),
        Bson::Double(v) => serde_json::Number::from_f64(*v)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(v.to_string())),
        Bson::String(v) => Value::String(v.clone()),
        Bson::Binary(v) => Value::String(format!("<binary {} bytes>", v.bytes.len())),
        other => Value::String(other.to_string()),
    };
    const CELL_LIMIT: usize = 2000;
    if out
        .as_str()
        .is_some_and(|text| text.chars().count() > CELL_LIMIT)
    {
        Value::String(format!(
            "{}…",
            out.as_str()
                .unwrap_or_default()
                .chars()
                .take(CELL_LIMIT)
                .collect::<String>()
        ))
    } else {
        out
    }
}
