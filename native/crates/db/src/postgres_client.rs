//! PostgreSQL driver with native TLS, bounded row streaming, and transactional edits.
use crate::{
    connection::ResolvedConnection,
    edit_apply::{build_statements, Change, EditInfo, Engine as EditEngine},
    edit_meta::{read_postgres, CatalogRows},
    postgres_values::{loopback, pg_params, row_values, stream_query, string, truth},
    sql_policy::{explain_sql, is_write_statement},
    types::{
        DbColumn, DbTable, DbTableList, Driver, Engine, QueryResult, RunOptions, MAX_NODE_ITEMS,
        MAX_RESULT_ROWS,
    },
};
use native_tls::TlsConnector;
use postgres::{CancelToken, Client, Config, NoTls};
use postgres_native_tls::MakeTlsConnector;
use serde_json::Value;
use std::{
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};

/// Connected PostgreSQL client. Operations run on dedicated worker threads.
pub struct PostgresClient {
    client: Arc<Mutex<Option<Client>>>,
    cancel_token: CancelToken,
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

impl PostgresClient {
    /// Opens PostgreSQL with Dawsha 1 compatible loopback certificate handling.
    pub fn connect(connection: &ResolvedConnection, timeout_ms: u64) -> Result<Self, String> {
        if connection.engine != Engine::Postgres {
            return Err("This connection is not PostgreSQL.".into());
        }
        let mut config = Config::new();
        config
            .host(&connection.host)
            .port(connection.port)
            .dbname(&connection.database);
        if !connection.user.is_empty() {
            config.user(&connection.user);
        }
        if !connection.password.is_empty() {
            config.password(&connection.password);
        }
        config.connect_timeout(std::time::Duration::from_millis(timeout_ms));
        config.application_name("Dawsha");
        let client = if connection.ssl {
            let mut builder = TlsConnector::builder();
            if loopback(&connection.host) {
                builder.danger_accept_invalid_certs(true);
            }
            config.connect(MakeTlsConnector::new(
                builder.build().map_err(|e| e.to_string())?,
            ))
        } else {
            config.connect(NoTls)
        }
        .map_err(|e| e.to_string())?;
        let cancel_token = client.cancel_token();
        Ok(Self {
            client: Arc::new(Mutex::new(Some(client))),
            cancel_token,
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
    }

    /// Interrupts the current PostgreSQL query using its backend cancellation token.
    pub fn cancel(&self) {
        self.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        let token = self.cancel_token.clone();
        let _ = thread::spawn(move || token.cancel_query(NoTls)).join();
    }

    /// Lists the databases of the server this login may connect to.
    pub fn databases(&self) -> Result<Vec<String>, String> {
        self.read_names("SELECT datname FROM pg_database WHERE datallowconn AND NOT datistemplate AND has_database_privilege(datname, 'CONNECT') ORDER BY 1", &[])
    }
    /// Lists non-system schemas.
    pub fn schemas(&self) -> Result<Vec<String>, String> {
        self.read_names("SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT IN ('pg_catalog','information_schema') AND schema_name NOT LIKE 'pg\\_toast%' AND schema_name NOT LIKE 'pg\\_temp%' ORDER BY 1", &[])
    }
    /// Lists tables and views in a schema, with a filter and a bounded result.
    pub fn tables(&self, schema: &str, filter: &str) -> Result<DbTableList, String> {
        let sql = format!("SELECT table_name, table_type FROM information_schema.tables WHERE table_schema = $1 AND ($2 = '' OR table_name ILIKE '%' || $2 || '%') ORDER BY 1 LIMIT {}", MAX_NODE_ITEMS + 1);
        let rows = self.rows(
            &sql,
            &[Value::String(schema.into()), Value::String(filter.into())],
        )?;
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
    /// Lists columns and primary-key membership for a table.
    pub fn columns(&self, schema: &str, table: &str) -> Result<Vec<DbColumn>, String> {
        let sql = "SELECT c.column_name,c.data_type,c.is_nullable,EXISTS (SELECT 1 FROM information_schema.key_column_usage k JOIN information_schema.table_constraints t ON t.constraint_name=k.constraint_name AND t.table_schema=k.table_schema WHERE t.constraint_type='PRIMARY KEY' AND k.table_schema=c.table_schema AND k.table_name=c.table_name AND k.column_name=c.column_name) FROM information_schema.columns c WHERE c.table_schema=$1 AND c.table_name=$2 ORDER BY c.ordinal_position";
        Ok(self
            .rows(
                sql,
                &[Value::String(schema.into()), Value::String(table.into())],
            )?
            .iter()
            .map(|r| DbColumn {
                name: string(r, 0),
                kind: string(r, 1),
                nullable: string(r, 2).eq_ignore_ascii_case("yes"),
                primary: truth(r.get(3)),
            })
            .collect())
    }
    /// Returns PostgreSQL edit metadata using information schema and index catalogs.
    pub fn edit_info(&self, schema: &str, table: &str) -> Result<EditInfo, String> {
        let mut rows = |sql: &str, params: &[Value]| self.rows(sql, params);
        read_postgres(&mut rows as &mut CatalogRows<'_>, schema, table)
    }
    /// Applies parameterized changes atomically and rolls back if any row count is not one.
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
        let statements = build_statements(EditEngine::Postgres, info, changes)?;
        self.with_client(move |client| {
            let mut tx = client.transaction().map_err(|e| e.to_string())?;
            for statement in &statements {
                failed.store(statement.change + 1, std::sync::atomic::Ordering::SeqCst);
                let owned = pg_params(&statement.params);
                let params = owned.iter().map(|p| p.as_ref()).collect::<Vec<_>>();
                let affected = tx.execute(&statement.sql, &params).map_err(|e| e.to_string())?;
                if (statement.sql.starts_with("UPDATE") || statement.sql.starts_with("DELETE")) && affected != 1 {
                    return Err(format!("This change matched {affected} rows instead of one, so nothing was changed. Reload the rows and try again."));
                }
            }
            failed.store(0, std::sync::atomic::Ordering::SeqCst);
            tx.commit().map_err(|e| e.to_string())?;
            Ok(statements.len())
        })
    }
    fn read_names(&self, sql: &str, params: &[Value]) -> Result<Vec<String>, String> {
        Ok(self
            .rows(sql, params)?
            .iter()
            .map(|r| string(r, 0))
            .collect())
    }
    fn rows(&self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, String> {
        let sql = sql.to_owned();
        let values = params.to_vec();
        self.with_client(move |client| {
            let owned = pg_params(&values);
            let refs = owned.iter().map(|p| p.as_ref()).collect::<Vec<_>>();
            let rows = client.query(&sql, &refs).map_err(|e| e.to_string())?;
            Ok(rows.iter().map(row_values).collect())
        })
    }
    fn with_client<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Client) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let client = Arc::clone(&self.client);
        thread::spawn(move || {
            let mut guard = client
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

impl Driver for PostgresClient {
    fn query(&self, sql: &str, options: RunOptions) -> Result<QueryResult, String> {
        if options.read_only && is_write_statement(Engine::Postgres, sql) {
            return Err("This connection is read only.".into());
        }
        self.cancel
            .store(false, std::sync::atomic::Ordering::SeqCst);
        let sql = sql.to_owned();
        let client = Arc::clone(&self.client);
        let cancel = Arc::clone(&self.cancel);
        thread::spawn(move || {
            let started = Instant::now();
            let mut guard = client
                .lock()
                .map_err(|_| "The database connection is unavailable.".to_owned())?;
            let live = guard
                .as_mut()
                .ok_or_else(|| "The database connection is closed.".to_owned())?;
            live.batch_execute(&format!("SET statement_timeout = {}", options.timeout_ms))
                .map_err(|e| e.to_string())?;
            if options.read_only {
                live.batch_execute("BEGIN READ ONLY")
                    .map_err(|e| e.to_string())?;
            }
            let result = stream_query(live, &sql, options, started, &cancel);
            if options.read_only {
                let _ = live.batch_execute("ROLLBACK");
            }
            result
        })
        .join()
        .map_err(|_| "The database worker stopped unexpectedly.".to_owned())?
    }
    fn explain(&self, sql: &str) -> Result<QueryResult, String> {
        let safe = explain_sql(Engine::Postgres, sql)?;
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
        let client = Arc::clone(&self.client);
        thread::spawn(move || {
            let mut guard = client
                .lock()
                .map_err(|_| "The database connection is unavailable.".to_owned())?;
            guard.take();
            Ok(())
        })
        .join()
        .map_err(|_| "The database worker stopped unexpectedly.".to_owned())?
    }
}
