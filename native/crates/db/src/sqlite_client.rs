//! SQLite database client with bounded results, Explain, and transactional edits.
use crate::{
    edit_apply::{build_statements, Change, EditInfo, Engine},
    edit_meta::{build_info, RawColumn, RawKey},
    types::{DbCell, Driver, QueryResult, RunOptions, MAX_CELL_CHARS, MAX_RESULT_ROWS},
};
use rusqlite::{types::ValueRef, Connection, OpenFlags};
use serde_json::Value;
use std::{path::Path, time::Instant};

/// SQLite client opened from an explicit database path.
pub struct SqliteClient {
    connection: Connection,
}
impl SqliteClient {
    /// Opens a file read-only or read-write. Missing files are not created in read-only mode.
    pub fn open(path: &Path, read_only: bool) -> Result<Self, String> {
        let flags = if read_only {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
        };
        let connection = Connection::open_with_flags(path, flags).map_err(|e| e.to_string())?;
        Ok(Self { connection })
    }
    /// Executes setup SQL, primarily useful for local database creation and tests.
    pub fn execute_batch(&self, sql: &str) -> Result<(), String> {
        self.connection
            .execute_batch(sql)
            .map_err(|e| e.to_string())
    }
    /// Reads an editable schema and unique key metadata from SQLite pragmas.
    pub fn edit_info(&self, table: &str) -> Result<EditInfo, String> {
        let exists: Option<String> = self.connection.query_row("SELECT type FROM sqlite_master WHERE name = ?1 COLLATE NOCASE AND type IN ('table','view')", [table], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
        let mut stmt = self.connection.prepare("SELECT name, type, \"notnull\", dflt_value, pk, hidden FROM pragma_table_xinfo(?1)").map_err(|e| e.to_string())?;
        let catalog = stmt
            .query_map([table], |r| {
                Ok(RawColumn {
                    name: r.get(0)?,
                    kind: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    nullable: r.get::<_, i64>(2)? == 0,
                    has_default: r.get::<_, Option<String>>(3)?.is_some(),
                    auto: r.get::<_, i64>(4)? == 1
                        && r.get::<_, Option<String>>(1)?
                            .unwrap_or_default()
                            .trim()
                            .eq_ignore_ascii_case("integer"),
                    read_only: r.get::<_, i64>(5)? >= 2,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let mut primary = self
            .connection
            .prepare("SELECT name, pk FROM pragma_table_xinfo(?1) WHERE pk > 0 ORDER BY pk")
            .map_err(|e| e.to_string())?;
        let mut keys = primary
            .query_map([table], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?
            .map(|row| {
                row.map(|(column, _)| RawKey {
                    index: "primary".into(),
                    primary: true,
                    column,
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let mut indexes = self
            .connection
            .prepare("SELECT name FROM pragma_index_list(?1) WHERE \"unique\" = 1 AND partial = 0")
            .map_err(|e| e.to_string())?;
        let index_names = indexes
            .query_map([table], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        for index in index_names {
            let mut members = self
                .connection
                .prepare("SELECT name FROM pragma_index_info(?1) ORDER BY seqno")
                .map_err(|e| e.to_string())?;
            let columns = members
                .query_map([&index], |r| r.get::<_, Option<String>>(0))
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            keys.extend(columns.into_iter().map(|column| RawKey {
                index: index.clone(),
                primary: false,
                column: column.unwrap_or_else(|| "\0expression".into()),
            }));
        }
        Ok(build_info(
            "main",
            table,
            exists.as_deref() == Some("table"),
            catalog,
            keys,
        ))
    }
    /// Applies changes in a single transaction; any statement failure rolls the batch back.
    pub fn apply(&mut self, info: &EditInfo, changes: &[Change]) -> Result<usize, String> {
        let statements = build_statements(Engine::Sqlite, info, changes)?;
        let tx = self.connection.transaction().map_err(|e| e.to_string())?;
        for statement in &statements {
            let affected = tx
                .execute(
                    &statement.sql,
                    rusqlite::params_from_iter(statement.params.iter().map(to_sql_value)),
                )
                .map_err(|e| e.to_string())?;
            if (statement.sql.starts_with("UPDATE") || statement.sql.starts_with("DELETE"))
                && affected != 1
            {
                return Err(format!("This change matched {affected} rows instead of one, so nothing was changed. Reload the rows and try again."));
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(statements.len())
    }
}
impl Driver for SqliteClient {
    fn query(&self, sql: &str, options: RunOptions) -> Result<QueryResult, String> {
        let started = Instant::now();
        let mut statement = self.connection.prepare(sql).map_err(|e| e.to_string())?;
        if options.read_only && !statement.readonly() {
            return Err("This connection is read only.".into());
        }
        let columns: Vec<String> = statement
            .column_names()
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        if columns.is_empty() {
            let affected = statement.execute([]).map_err(|e| e.to_string())?;
            return Ok(QueryResult {
                columns,
                rows: Vec::new(),
                row_count: 0,
                truncated: false,
                ms: elapsed(started),
                affected: Some(u64::try_from(affected).unwrap_or(u64::MAX)),
            });
        }
        let cap = options.max_rows.clamp(1, MAX_RESULT_ROWS);
        let mut rows_iter = statement.query([]).map_err(|e| e.to_string())?;
        let mut rows = Vec::new();
        while rows.len() <= cap {
            let Some(row) = rows_iter.next().map_err(|e| e.to_string())? else {
                break;
            };
            let mut values = Vec::with_capacity(columns.len());
            for index in 0..columns.len() {
                values.push(cell(row.get_ref(index).map_err(|e| e.to_string())?));
            }
            rows.push(values);
        }
        let truncated = rows.len() > cap;
        rows.truncate(cap);
        Ok(QueryResult {
            row_count: rows.len(),
            columns,
            rows,
            truncated,
            ms: elapsed(started),
            affected: None,
        })
    }
    fn explain(&self, sql: &str) -> Result<QueryResult, String> {
        self.query(
            &format!("EXPLAIN QUERY PLAN {sql}"),
            RunOptions {
                max_rows: MAX_RESULT_ROWS,
                timeout_ms: 30_000,
                read_only: true,
            },
        )
    }
    fn close(&self) -> Result<(), String> {
        Ok(())
    }
}
fn elapsed(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}
fn cell(value: ValueRef<'_>) -> DbCell {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(v) => Value::from(v),
        ValueRef::Real(v) => Value::from(v),
        ValueRef::Text(v) => {
            let text = String::from_utf8_lossy(v);
            if text.chars().count() > MAX_CELL_CHARS {
                Value::String(text.chars().take(MAX_CELL_CHARS).collect())
            } else {
                Value::String(text.into_owned())
            }
        }
        ValueRef::Blob(v) => Value::String(format!("<binary {} bytes>", v.len())),
    }
}
fn to_sql_value(value: &Value) -> rusqlite::types::Value {
    match value {
        Value::Null => rusqlite::types::Value::Null,
        Value::Bool(v) => rusqlite::types::Value::Integer(i64::from(*v)),
        Value::Number(v) => v
            .as_i64()
            .map(rusqlite::types::Value::Integer)
            .or_else(|| v.as_f64().map(rusqlite::types::Value::Real))
            .unwrap_or(rusqlite::types::Value::Null),
        Value::String(v) => rusqlite::types::Value::Text(v.clone()),
        _ => rusqlite::types::Value::Text(value.to_string()),
    }
}
use rusqlite::OptionalExtension;
