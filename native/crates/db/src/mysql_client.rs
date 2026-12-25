//! MySQL driver with native TLS, bounded streaming, and transactional edits.
use crate::{
    connection::ResolvedConnection,
    edit_apply::{build_statements, Change, EditInfo, Engine as EditEngine},
    edit_meta::{read_mysql, CatalogRows},
    mysql_values::{cell_size, loopback, millis, mysql_optional_value, string},
    sql_policy::{explain_sql, is_write_statement},
    types::{
        DbColumn, DbTable, DbTableList, Driver, Engine, Origin, QueryResult, RunOptions,
        MAX_NODE_ITEMS, MAX_RESULT_ROWS,
    },
};
use mysql::{
    consts::ColumnFlags, prelude::Queryable, Conn, Opts, OptsBuilder, SslOpts, Value as MysqlValue,
};
use serde_json::Value;
use std::{
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};

/// Connected MySQL client. Database calls run on dedicated worker threads.
pub struct MysqlClient {
    conn: Arc<Mutex<Option<Conn>>>,
    opts: Opts,
    connection_id: u32,
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

impl MysqlClient {
    /// Opens MySQL or MariaDB with Dawsha 1 compatible TLS validation.
    pub fn connect(connection: &ResolvedConnection, timeout_ms: u64) -> Result<Self, String> {
        if connection.engine != Engine::Mysql {
            return Err("This connection is not MySQL.".into());
        }
        let mut builder = OptsBuilder::new()
            .ip_or_hostname(Some(connection.host.clone()))
            .tcp_port(connection.port)
            .user(if connection.user.is_empty() {
                None
            } else {
                Some(connection.user.clone())
            })
            .pass(if connection.password.is_empty() {
                None
            } else {
                Some(connection.password.clone())
            })
            .db_name(if connection.database.is_empty() {
                None
            } else {
                Some(connection.database.clone())
            })
            .tcp_connect_timeout(Some(std::time::Duration::from_millis(timeout_ms)));
        if connection.ssl {
            builder = builder.ssl_opts(Some(
                SslOpts::default()
                    .with_danger_accept_invalid_certs(loopback(&connection.host))
                    .with_danger_skip_domain_validation(loopback(&connection.host)),
            ));
        }
        let opts = Opts::from(builder);
        let mut conn = Conn::new(opts.clone()).map_err(|e| e.to_string())?;
        let connection_id = conn
            .query_first::<u32, _>("SELECT CONNECTION_ID()")
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "The server did not return a connection identifier.".to_owned())?;
        Ok(Self {
            conn: Arc::new(Mutex::new(Some(conn))),
            opts,
            connection_id,
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
    }
    /// Stops an active query through a separate MySQL control connection.
    pub fn cancel(&self) {
        self.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        let opts = self.opts.clone();
        let id = self.connection_id;
        let _ = thread::spawn(move || {
            if let Ok(mut conn) = Conn::new(opts) {
                let _ = conn.query_drop(format!("KILL QUERY {id}"));
            }
        })
        .join();
    }
    /// Lists non-system schemas.
    pub fn schemas(&self) -> Result<Vec<String>, String> {
        self.names("SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT IN ('information_schema','mysql','performance_schema','sys') ORDER BY 1", vec![])
    }
    /// Lists tables and views in a schema with a name filter and result cap.
    pub fn tables(&self, schema: &str, filter: &str) -> Result<DbTableList, String> {
        let sql = format!("SELECT table_name,table_type FROM information_schema.tables WHERE table_schema=? AND (?='' OR table_name LIKE CONCAT('%',?,'%')) ORDER BY 1 LIMIT {}", MAX_NODE_ITEMS + 1);
        let rows = self.rows(&sql, vec![schema.into(), filter.into(), filter.into()])?;
        let more = rows.len() > MAX_NODE_ITEMS;
        Ok(DbTableList {
            tables: rows
                .into_iter()
                .take(MAX_NODE_ITEMS)
                .map(|r| DbTable {
                    name: string(&r, 0),
                    kind: string(&r, 1),
                })
                .collect(),
            more,
        })
    }
    /// Lists table columns and primary-key membership.
    pub fn columns(&self, schema: &str, table: &str) -> Result<Vec<DbColumn>, String> {
        let rows = self.rows("SELECT column_name,column_type,is_nullable,column_key FROM information_schema.columns WHERE table_schema=? AND table_name=? ORDER BY ordinal_position", vec![schema.into(), table.into()])?;
        Ok(rows
            .iter()
            .map(|r| DbColumn {
                name: string(r, 0),
                kind: string(r, 1),
                nullable: string(r, 2).eq_ignore_ascii_case("yes"),
                primary: string(r, 3) == "PRI",
            })
            .collect())
    }
    /// Returns MySQL edit metadata using information schema and index catalogs.
    pub fn edit_info(&self, schema: &str, table: &str) -> Result<EditInfo, String> {
        let mut rows = |sql: &str, params: &[Value]| self.rows(sql, params.to_vec());
        read_mysql(&mut rows as &mut CatalogRows<'_>, schema, table)
    }
    /// Applies parameterized changes atomically and rolls back on a failed statement.
    pub fn apply(&self, info: &EditInfo, changes: &[Change]) -> Result<usize, String> {
        self.apply_marking(info, changes, &Arc::default())
    }
    /// Like apply, leaving in failed one more than the index of the change that was
    /// running when it failed, or zero when none was.
    pub fn apply_marking(
        &self,
        info: &EditInfo,
        changes: &[Change],
        failed: &Arc<std::sync::atomic::AtomicUsize>,
    ) -> Result<usize, String> {
        let failed = Arc::clone(failed);
        let statements = build_statements(EditEngine::Mysql, info, changes)?;
        self.with_conn(move |conn| {
            conn.query_drop("START TRANSACTION").map_err(|e| e.to_string())?;
            for statement in &statements {
                failed.store(statement.change + 1, std::sync::atomic::Ordering::SeqCst);
                let params = MysqlParams::from_values(&statement.params);
                let result = conn.exec_iter(&statement.sql, params.0).map_err(|e| e.to_string())?;
                let affected = result.affected_rows();
                drop(result);
                if (statement.sql.starts_with("UPDATE") || statement.sql.starts_with("DELETE")) && affected != 1 {
                    let _ = conn.query_drop("ROLLBACK");
                    return Err(format!("This change matched {affected} rows instead of one, so nothing was changed. Reload the rows and try again."));
                }
            }
            failed.store(0, std::sync::atomic::Ordering::SeqCst);
            conn.query_drop("COMMIT").map_err(|e| e.to_string())?;
            Ok(statements.len())
        })
    }
    fn names(&self, sql: &str, params: Vec<Value>) -> Result<Vec<String>, String> {
        Ok(self
            .rows(sql, params)?
            .iter()
            .map(|r| string(r, 0))
            .collect())
    }
    fn rows(&self, sql: &str, params: Vec<Value>) -> Result<Vec<Vec<Value>>, String> {
        let sql = sql.to_owned();
        self.with_conn(move |conn| {
            let params = MysqlParams::from_values(&params);
            let result = conn.exec_iter(&sql, params.0).map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            for row in result {
                let row = row.map_err(|e| e.to_string())?;
                let binary_columns = row
                    .columns_ref()
                    .iter()
                    .map(|c| c.flags().contains(ColumnFlags::BINARY_FLAG))
                    .collect::<Vec<_>>();
                out.push(
                    row.unwrap_raw()
                        .into_iter()
                        .enumerate()
                        .map(|(index, value)| {
                            let binary = binary_columns.get(index).copied().unwrap_or(false);
                            mysql_optional_value(value, binary)
                        })
                        .collect(),
                );
            }
            Ok(out)
        })
    }
    fn with_conn<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Conn) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let conn = Arc::clone(&self.conn);
        thread::spawn(move || {
            let mut guard = conn
                .lock()
                .map_err(|_| "The database connection is unavailable.".to_owned())?;
            let live = guard
                .as_mut()
                .ok_or_else(|| "The database connection is closed.".to_owned())?;
            work(live)
        })
        .join()
        .map_err(|_| "The database worker stopped unexpectedly.".to_owned())?
    }
}

impl Driver for MysqlClient {
    fn query(&self, sql: &str, options: RunOptions) -> Result<QueryResult, String> {
        if options.read_only && is_write_statement(Engine::Mysql, sql) {
            return Err("This connection is read only.".into());
        }
        self.cancel
            .store(false, std::sync::atomic::Ordering::SeqCst);
        let sql = sql.to_owned();
        let conn = Arc::clone(&self.conn);
        let cancel = Arc::clone(&self.cancel);
        let opts = self.opts.clone();
        let connection_id = self.connection_id;
        thread::spawn(move || {
            let started = Instant::now();
            let mut guard = conn
                .lock()
                .map_err(|_| "The database connection is unavailable.".to_owned())?;
            let live = guard
                .as_mut()
                .ok_or_else(|| "The database connection is closed.".to_owned())?;
            live.query_drop(format!(
                "SET SESSION MAX_EXECUTION_TIME = {}",
                options.timeout_ms
            ))
            .map_err(|e| e.to_string())?;
            if options.read_only {
                // The text protocol takes several statements at once; preparing refuses all but one.
                live.prep(sql.as_str()).map_err(|e| e.to_string())?;
                live.query_drop("START TRANSACTION READ ONLY")
                    .map_err(|e| e.to_string())?;
            }
            let timeout = options.timeout_ms;
            let (done_tx, done_rx) = std::sync::mpsc::channel();
            let timer = thread::spawn(move || {
                if done_rx
                    .recv_timeout(std::time::Duration::from_millis(timeout))
                    .is_err()
                {
                    if let Ok(mut control) = Conn::new(opts) {
                        let _ = control.query_drop(format!("KILL QUERY {connection_id}"));
                    }
                }
            });
            let outcome = stream(live, &sql, options, started, &cancel);
            let _ = done_tx.send(());
            let _ = timer.join();
            if options.read_only {
                let _ = live.query_drop("ROLLBACK");
            }
            outcome
        })
        .join()
        .map_err(|_| "The database worker stopped unexpectedly.".to_owned())?
    }
    fn explain(&self, sql: &str) -> Result<QueryResult, String> {
        let safe = explain_sql(Engine::Mysql, sql)?;
        self.query(
            &safe,
            RunOptions {
                max_rows: MAX_RESULT_ROWS,
                timeout_ms: 30_000,
                read_only: true,
            },
        )
    }
    fn close(&self) -> Result<(), String> {
        let conn = Arc::clone(&self.conn);
        thread::spawn(move || {
            let mut guard = conn
                .lock()
                .map_err(|_| "The database connection is unavailable.".to_owned())?;
            guard.take();
            Ok(())
        })
        .join()
        .map_err(|_| "The database worker stopped unexpectedly.".to_owned())?
    }
}

fn stream(
    conn: &mut Conn,
    sql: &str,
    options: RunOptions,
    started: Instant,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<QueryResult, String> {
    let mut result = conn.query_iter(sql).map_err(|e| e.to_string())?;
    let columns = result
        .columns()
        .as_ref()
        .iter()
        .map(|c| c.name_str().into_owned())
        .collect::<Vec<_>>();
    let binary_columns = result
        .columns()
        .as_ref()
        .iter()
        .map(|c| c.flags().contains(ColumnFlags::BINARY_FLAG))
        .collect::<Vec<_>>();
    let sources: Vec<_> = result
        .columns()
        .as_ref()
        .iter()
        .map(|c| {
            let table = c.org_table_str().into_owned();
            (!table.is_empty()).then(|| {
                let schema = c.schema_str().into_owned();
                (schema, table, c.org_name_str().into_owned())
            })
        })
        .collect();
    let affected = result.affected_rows();
    if columns.is_empty() {
        return Ok(QueryResult {
            columns,
            rows: Vec::new(),
            row_count: 0,
            truncated: false,
            ms: millis(started),
            affected: Some(affected),
            origin: None,
        });
    }
    let cap = options.max_rows.clamp(1, MAX_RESULT_ROWS);
    let mut rows = Vec::new();
    let mut budget = 5 * 1024 * 1024usize;
    let mut truncated = false;
    let Some(rows_iter) = result.iter() else {
        return Ok(QueryResult {
            columns,
            rows,
            row_count: 0,
            truncated: false,
            ms: millis(started),
            affected: None,
            origin: None,
        });
    };
    for row in rows_iter {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("The query was cancelled.".into());
        }
        let row = row.map_err(|e| {
            let message = e.to_string();
            if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                "The query was cancelled.".to_owned()
            } else if message
                .to_ascii_lowercase()
                .contains("maximum execution time")
                || message
                    .to_ascii_lowercase()
                    .contains("query execution was interrupted")
            {
                "The query took too long and was stopped.".into()
            } else {
                message
            }
        })?;
        if rows.len() >= cap {
            truncated = true;
            break;
        }
        let values = row
            .unwrap_raw()
            .into_iter()
            .enumerate()
            .map(|(index, value)| {
                mysql_optional_value(value, binary_columns.get(index).copied().unwrap_or(false))
            })
            .collect::<Vec<_>>();
        let cost = values.iter().map(cell_size).sum::<usize>();
        if cost > budget {
            truncated = true;
            break;
        }
        budget -= cost;
        rows.push(values);
    }
    Ok(QueryResult {
        row_count: rows.len(),
        columns,
        rows,
        truncated,
        ms: millis(started),
        affected: None,
        origin: Origin::of(&sources),
    })
}
struct MysqlParams(Vec<MysqlValue>);
impl MysqlParams {
    fn from_values(values: &[Value]) -> Self {
        Self(
            values
                .iter()
                .map(|v| match v {
                    Value::Null => MysqlValue::NULL,
                    Value::Bool(v) => MysqlValue::Int(i64::from(*v)),
                    Value::Number(v) => v
                        .as_i64()
                        .map(MysqlValue::Int)
                        .or_else(|| v.as_u64().map(MysqlValue::UInt))
                        .or_else(|| v.as_f64().map(MysqlValue::Double))
                        .unwrap_or_else(|| MysqlValue::Bytes(v.to_string().into_bytes())),
                    Value::String(v) => MysqlValue::Bytes(v.as_bytes().to_vec()),
                    other => MysqlValue::Bytes(other.to_string().into_bytes()),
                })
                .collect(),
        )
    }
}
