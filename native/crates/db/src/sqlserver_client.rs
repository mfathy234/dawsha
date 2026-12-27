//! SQL Server driver with bounded queries and transactional row edits.
use crate::{
    connection::ResolvedConnection,
    edit_apply::{build_statements, Change, EditInfo, Engine as EditEngine},
    edit_meta::{read_sql_server, CatalogRows},
    sql_policy::{explain_sql, is_write_statement},
    sqlserver_auth::windows_account,
    sqlserver_values::{json_text, json_value, loopback, param_to_string, row_values, tds_value},
    types::{
        DbColumn, DbTable, DbTableList, Driver, Engine, QueryResult, RunOptions, MAX_NODE_ITEMS,
        MAX_RESULT_ROWS,
    },
};
use futures_util::{future::select_ok, StreamExt};
use serde_json::Value;
use std::{
    net::{SocketAddr, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};
use tiberius::{AuthMethod, Client, Config, EncryptionLevel, Query, QueryItem};
use tokio::{
    net::TcpStream,
    runtime::Runtime,
    time::{timeout, Duration},
};
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

type TdsClient = Client<Compat<TcpStream>>;

fn unreachable_text(error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::ConnectionRefused {
        return "Nothing answers at this host and port. Check that SQL Server is running, that TCP/IP is turned on for it, and that the port is right.".to_owned();
    }
    error.to_string()
}

/// Connected SQL Server client. Network work runs on a private Tokio runtime.
pub struct SqlServerClient {
    client: Mutex<Option<TdsClient>>,
    runtime: Arc<Runtime>,
    config: Arc<Config>,
    address: std::net::SocketAddr,
    session: i32,
    cancelled: Arc<AtomicBool>,
}

impl SqlServerClient {
    /// Connects with SQL Server TLS and Windows authentication settings.
    pub fn connect(connection: &ResolvedConnection, timeout_ms: u64) -> Result<Self, String> {
        if connection.engine != Engine::SqlServer {
            return Err("This connection is not SQL Server.".into());
        }
        let mut config = Config::new();
        config.host(&connection.host);
        config.port(connection.port);
        if !connection.database.is_empty() {
            config.database(&connection.database);
        }
        config.application_name("Dawsha");
        config.readonly(connection.read_only);
        config.encryption(if connection.ssl {
            EncryptionLevel::Required
        } else {
            EncryptionLevel::NotSupported
        });
        if connection.ssl && loopback(&connection.host) {
            config.trust_cert();
        }
        if connection.auth_windows {
            #[cfg(windows)]
            {
                let (domain, user) = windows_account(&connection.user);
                let account = if domain.is_empty() {
                    user
                } else {
                    format!("{domain}\\{user}")
                };
                config.authentication(AuthMethod::windows(account, &connection.password));
            }
            #[cfg(not(windows))]
            {
                return Err("Windows account authentication is only available on Windows.".into());
            }
        } else if !connection.user.is_empty() {
            config.authentication(AuthMethod::sql_server(
                &connection.user,
                &connection.password,
            ));
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let addresses: Vec<SocketAddr> = config
            .get_addr()
            .to_socket_addrs()
            .map_err(|e| e.to_string())?
            .collect();
        if addresses.is_empty() {
            return Err("The SQL Server address could not be resolved.".to_owned());
        }
        let control_config = config.clone();
        let (address, mut live) = runtime.block_on(async {
            // A name such as localhost has more than one address and the server may listen on any.
            // They are tried together, since Windows takes seconds to give up on a wrong one.
            let tries = addresses.iter().map(|at| Box::pin(TcpStream::connect(*at)));
            let (socket, _) = timeout(Duration::from_millis(timeout_ms), select_ok(tries))
                .await
                .map_err(|_| "The SQL Server connection timed out.".to_owned())?
                .map_err(|e| unreachable_text(&e))?;
            let address = socket.peer_addr().map_err(|e| e.to_string())?;
            let live = timeout(
                Duration::from_millis(timeout_ms),
                Client::connect(config, socket.compat_write()),
            )
            .await
            .map_err(|_| "The SQL Server connection timed out.".to_owned())?
            .map_err(|e| e.to_string())?;
            Ok::<_, String>((address, live))
        })?;
        let session = runtime.block_on(async {
            let rows = live
                .simple_query("SELECT CAST(@@SPID AS int)")
                .await
                .map_err(|e| e.to_string())?
                .into_first_result()
                .await
                .map_err(|e| e.to_string())?;
            rows.first()
                .and_then(|row| row.try_get::<i32, _>(0).ok().flatten())
                .ok_or_else(|| "SQL Server did not return a session identifier.".to_owned())
        })?;
        Ok(Self {
            client: Mutex::new(Some(live)),
            runtime: Arc::new(runtime),
            config: Arc::new(control_config),
            address,
            session,
            cancelled: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Requests cancellation of the active query.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let runtime = Arc::clone(&self.runtime);
        let config = Arc::clone(&self.config);
        let address = self.address;
        let session = self.session;
        let _ = std::thread::spawn(move || {
            let _ = runtime.block_on(async move {
                let socket = timeout(Duration::from_secs(5), TcpStream::connect(address))
                    .await
                    .map_err(|_| "The SQL Server cancellation timed out.".to_owned())?
                    .map_err(|e| e.to_string())?;
                let mut control = timeout(
                    Duration::from_secs(5),
                    Client::connect((*config).clone(), socket.compat_write()),
                )
                .await
                .map_err(|_| "The SQL Server cancellation timed out.".to_owned())?
                .map_err(|e| e.to_string())?;
                control
                    .simple_query(format!("KILL {session}"))
                    .await
                    .map_err(|e| e.to_string())?
                    .into_results()
                    .await
                    .map_err(|e| e.to_string())?;
                Ok::<(), String>(())
            });
        });
    }

    /// Lists accessible online databases.
    pub fn databases(&self) -> Result<Vec<String>, String> {
        Ok(self.rows("SELECT name FROM sys.databases WHERE state=0 AND HAS_DBACCESS(name)=1 ORDER BY name", &[])?.iter().map(|r| json_text(r, 0)).collect())
    }
    /// Lists user schemas.
    pub fn schemas(&self) -> Result<Vec<String>, String> {
        Ok(self.rows("SELECT name FROM sys.schemas WHERE name NOT IN ('sys','INFORMATION_SCHEMA','guest') AND schema_id < 16384 ORDER BY name", &[])?.iter().map(|r| json_text(r, 0)).collect())
    }
    /// Lists matching tables and views, bounded to the explorer limit.
    pub fn tables(&self, schema: &str, filter: &str) -> Result<DbTableList, String> {
        let escaped = filter
            .replace('[', "[[]")
            .replace('%', "[%]")
            .replace('_', "[_]");
        let sql = format!("SELECT TOP {} table_name,table_type FROM information_schema.tables WHERE table_schema=@P1 AND (@P2='' OR table_name LIKE '%' + @P3 + '%') ORDER BY 1", MAX_NODE_ITEMS + 1);
        let rows = self.rows(&sql, &[schema, filter, &escaped])?;
        Ok(DbTableList {
            more: rows.len() > MAX_NODE_ITEMS,
            tables: rows
                .into_iter()
                .take(MAX_NODE_ITEMS)
                .map(|r| DbTable {
                    name: json_text(&r, 0),
                    kind: json_text(&r, 1),
                })
                .collect(),
        })
    }
    /// Lists table columns and primary-key membership.
    pub fn columns(&self, schema: &str, table: &str) -> Result<Vec<DbColumn>, String> {
        let rows = self.rows("SELECT c.column_name,c.data_type,c.is_nullable,CASE WHEN EXISTS(SELECT 1 FROM information_schema.key_column_usage k JOIN information_schema.table_constraints t ON t.constraint_name=k.constraint_name AND t.table_schema=k.table_schema WHERE t.constraint_type='PRIMARY KEY' AND k.table_schema=c.table_schema AND k.table_name=c.table_name AND k.column_name=c.column_name) THEN 1 ELSE 0 END FROM information_schema.columns c WHERE c.table_schema=@P1 AND c.table_name=@P2 ORDER BY c.ordinal_position", &[schema, table])?;
        Ok(rows
            .iter()
            .map(|r| DbColumn {
                name: json_text(r, 0),
                kind: json_text(r, 1),
                nullable: json_text(r, 2).eq_ignore_ascii_case("yes"),
                primary: json_value(r, 3).as_i64() == Some(1),
            })
            .collect())
    }
    /// Reads editable table shape and keys from SQL Server catalogs.
    pub fn edit_info(&self, schema: &str, table: &str) -> Result<EditInfo, String> {
        let mut read = |sql: &str, params: &[Value]| self.rows_values(sql, params);
        read_sql_server(&mut read as &mut CatalogRows<'_>, schema, table)
    }
    /// Applies prepared edits in one transaction and requires one affected row for updates/deletes.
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
        let statements = build_statements(EditEngine::SqlServer, info, changes)?;
        let applied = statements.len();
        let result = self.with_client(move |client| Box::pin(async move {
            client.simple_query("BEGIN TRANSACTION").await.map_err(|e| e.to_string())?.into_results().await.map_err(|e| e.to_string())?;
            let edits = async {
                for statement in statements {
                    failed.store(statement.change + 1, std::sync::atomic::Ordering::SeqCst);
                    let mut query = Query::new(statement.sql);
                    for param in statement.params { query.bind(param_to_string(&param)); }
                    let affected = query.execute(client).await.map_err(|e| e.to_string())?.total();
                    if affected != 1 {
                        return Err(format!("This change matched {affected} rows instead of one, so nothing was changed. Reload the rows and try again."));
                    }
                }
                Ok::<(), String>(())
            }.await;
            if let Err(error) = edits {
                let _ = client.simple_query("ROLLBACK TRANSACTION").await;
                return Err(error);
            }
            failed.store(0, std::sync::atomic::Ordering::SeqCst);
            client.simple_query("COMMIT TRANSACTION").await.map_err(|e| e.to_string())?.into_results().await.map_err(|e| e.to_string())?;
            Ok(applied)
        }));
        result
    }

    fn rows(&self, sql: &str, params: &[&str]) -> Result<Vec<Vec<Value>>, String> {
        let values = params
            .iter()
            .map(|s| Value::String((*s).into()))
            .collect::<Vec<_>>();
        self.rows_values(sql, &values)
    }
    fn rows_values(&self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, String> {
        let sql = sql.to_owned();
        let params = params.iter().map(param_to_string).collect::<Vec<_>>();
        self.with_client(|client| {
            Box::pin(async move {
                let mut query = Query::new(sql);
                for param in params {
                    query.bind(param);
                }
                let stream = query.query(client).await.map_err(|e| e.to_string())?;
                let rows = stream
                    .into_first_result()
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(rows.iter().map(row_values).collect())
            })
        })
    }
    fn with_client<T>(
        &self,
        work: impl for<'a> FnOnce(
            &'a mut TdsClient,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<T, String>> + 'a>,
        >,
    ) -> Result<T, String> {
        let mut guard = self
            .client
            .lock()
            .map_err(|_| "The database connection is unavailable.".to_owned())?;
        let client = guard
            .as_mut()
            .ok_or_else(|| "The database connection is closed.".to_owned())?;
        self.runtime.block_on(work(client))
    }
}

impl Driver for SqlServerClient {
    fn query(&self, sql: &str, options: RunOptions) -> Result<QueryResult, String> {
        if options.read_only && is_write_statement(Engine::SqlServer, sql) {
            return Err("This connection is read only.".into());
        }
        let safe = sql.to_owned();
        self.cancelled.store(false, Ordering::SeqCst);
        let started = Instant::now();
        let cancel = Arc::clone(&self.cancelled);
        let result = self.with_client(move |client| Box::pin(async move {
            // SQL Server has no read-only transaction, so what a read might change is rolled back.
            if options.read_only {
                client.simple_query("BEGIN TRANSACTION").await.map_err(|e| e.to_string())?.into_results().await.map_err(|e| e.to_string())?;
            }
            let outcome: Result<QueryResult, String> = async {
            let mut stream = Query::new(safe).query(client).await.map_err(|e| e.to_string())?;
            let mut rows = Vec::new();
            let mut columns = Vec::new();
            let cap = options.max_rows.clamp(1, MAX_RESULT_ROWS);
            let mut truncated = false;
            loop {
                if cancel.load(Ordering::SeqCst) { return Err("The query was cancelled.".into()); }
                let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let remaining = options.timeout_ms.saturating_sub(elapsed);
                if remaining == 0 { return Err("The query took too long and was stopped.".into()); }
                let next = tokio::select! {
                    read = timeout(Duration::from_millis(remaining), stream.next()) => read.map_err(|_| "The query took too long and was stopped.".to_owned())?,
                    _ = tokio::time::sleep(Duration::from_millis(25)) => {
                        if cancel.load(Ordering::SeqCst) { return Err("The query was cancelled.".into()); }
                        continue;
                    }
                };
                let Some(item) = next else { break; };
                let item = item.map_err(|e| e.to_string())?;
                // Only the first result is shown. Its columns come before its rows, so an empty table keeps its header.
                if let QueryItem::Metadata(meta) = &item {
                    if meta.result_index() == 0 { columns = meta.columns().iter().map(|c| c.name().to_owned()).collect(); }
                }
                let Some(row) = item.into_row().filter(|row| row.result_index() == 0) else { continue; };
                if rows.len() == cap { truncated = true; } else { rows.push(row_values(&row)); }
            }
            Ok(QueryResult { row_count: rows.len(), columns, rows, truncated, ms: started.elapsed().as_millis().try_into().unwrap_or(u64::MAX), affected: None, origin: None })
            }.await;
            if options.read_only && outcome.is_ok() {
                client.simple_query("ROLLBACK TRANSACTION").await.map_err(|e| e.to_string())?.into_results().await.map_err(|e| e.to_string())?;
            } else if options.read_only {
                let _ = client.simple_query("ROLLBACK TRANSACTION").await;
            }
            outcome
        }));
        if result.as_ref().is_err_and(|error| {
            error == "The query took too long and was stopped."
                || error == "The query was cancelled."
        }) {
            if result
                .as_ref()
                .is_err_and(|error| error == "The query took too long and was stopped.")
            {
                self.cancel();
            }
            let _ = self.close();
        }
        result
    }
    fn explain(&self, sql: &str) -> Result<QueryResult, String> {
        let safe = explain_sql(Engine::SqlServer, sql)?;
        let started = Instant::now();
        self.with_client(|client| {
            Box::pin(async move {
                client
                    .simple_query("BEGIN TRANSACTION")
                    .await
                    .map_err(|e| e.to_string())?
                    .into_results()
                    .await
                    .map_err(|e| e.to_string())?;
                client
                    .simple_query("SET SHOWPLAN_TEXT ON")
                    .await
                    .map_err(|e| e.to_string())?
                    .into_results()
                    .await
                    .map_err(|e| e.to_string())?;
                let plan_result = client
                    .simple_query(safe)
                    .await
                    .map_err(|e| e.to_string())?
                    .into_first_result()
                    .await
                    .map_err(|e| e.to_string());
                let off = match client.simple_query("SET SHOWPLAN_TEXT OFF").await {
                    Ok(result) => result.into_results().await,
                    Err(error) => Err(error),
                };
                let rollback = match client.simple_query("ROLLBACK TRANSACTION").await {
                    Ok(result) => result.into_results().await,
                    Err(error) => Err(error),
                };
                let plan = plan_result?;
                off.map_err(|e| e.to_string())?;
                rollback.map_err(|e| e.to_string())?;
                let mut rows = plan
                    .iter()
                    .take(MAX_RESULT_ROWS)
                    .map(|r| vec![tds_value(r, 0)])
                    .collect::<Vec<_>>();
                let truncated = plan.len() > MAX_RESULT_ROWS;
                let count = rows.len();
                Ok(QueryResult {
                    columns: vec!["Execution plan".into()],
                    rows: std::mem::take(&mut rows),
                    row_count: count,
                    truncated,
                    ms: started.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
                    affected: None,
                    origin: None,
                })
            })
        })
    }
    fn close(&self) -> Result<(), String> {
        let mut guard = self
            .client
            .lock()
            .map_err(|_| "The database connection is unavailable.".to_owned())?;
        guard.take();
        Ok(())
    }
}
