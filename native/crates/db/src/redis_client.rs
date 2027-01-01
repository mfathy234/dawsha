//! Synchronous Redis driver with bounded reads and guarded row edits.

use crate::{
    connection::ResolvedConnection,
    edit_apply::{EditColumn, EditInfo},
    redis_command::{self, RedisClass},
    redis_edit::{RedisKeyInfo, RedisKind},
    redis_read::Grid,
    redis_values,
    types::{
        DbTable, DbTableList, Driver, Engine, QueryResult, RunOptions, MAX_NODE_ITEMS,
        MAX_RESULT_ROWS,
    },
};
use redis::{
    Connection, ConnectionAddr, ConnectionLike, ErrorKind, IntoConnectionInfo, RedisConnectionInfo,
    RedisError, Value,
};
use serde_json::Value as Json;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// Redis connection used by one database request at a time.
pub struct RedisClient {
    conn: Mutex<Connection>,
    database: u16,
}

impl RedisClient {
    /// Opens Redis without placing credentials in an error or URL.
    pub fn connect(connection: &ResolvedConnection, timeout_ms: u64) -> Result<Self, String> {
        if connection.engine != Engine::Redis {
            return Err("This connection is not Redis.".into());
        }
        let host = connection.host.clone();
        let port = connection.port;
        let addr = if connection.ssl {
            ConnectionAddr::TcpTls {
                host: host.clone(),
                port,
                insecure: loopback(&host),
                tls_params: None,
            }
        } else {
            ConnectionAddr::Tcp(host, port)
        };
        let database = if connection.database.is_empty() {
            0
        } else {
            connection
                .database
                .parse::<u16>()
                .map_err(|_| "The database number must be a whole number, such as 0.")?
        };
        let mut settings = RedisConnectionInfo::default()
            .set_db(database.into())
            .set_skip_set_lib_name();
        if !connection.user.is_empty() {
            settings = settings.set_username(&connection.user);
        }
        if !connection.password.is_empty() {
            settings = settings.set_password(&connection.password);
        }
        let info = addr
            .into_connection_info()
            .map_err(|_| "The Redis connection could not be opened.".to_owned())?
            .set_redis_settings(settings);
        let client = redis::Client::open(info)
            .map_err(|_| "The Redis connection could not be opened.".to_owned())?;
        let conn = client
            .get_connection_with_timeout(Duration::from_millis(timeout_ms.min(10_000)))
            .map_err(connect_error)?;
        conn.set_read_timeout(Some(Duration::from_secs(30)))
            .map_err(|_| "The Redis read timeout could not be set.")?;
        conn.set_write_timeout(Some(Duration::from_secs(10)))
            .map_err(|_| "The Redis write timeout could not be set.")?;
        Ok(Self {
            conn: Mutex::new(conn),
            database,
        })
    }

    pub(crate) fn run(&self, args: &[Vec<u8>]) -> Result<Value, String> {
        let mut command = redis::cmd(
            std::str::from_utf8(args.first().ok_or("Write one Redis command.")?)
                .map_err(|_| "The command name is not text.")?,
        );
        for arg in args.iter().skip(1) {
            command.arg(arg);
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "The Redis connection is not available.".to_owned())?;
        let reply = conn.req_command(&command).map_err(server_error)?;
        match &reply {
            Value::ServerError(error) => Err(server_error(error.clone().into())),
            _ => Ok(reply),
        }
    }

    /// Runs several commands in one round trip. An error of one command is its reply.
    pub(crate) fn run_all(&self, commands: &[Vec<Vec<u8>>]) -> Result<Vec<Value>, String> {
        let mut pipe = redis::pipe();
        for args in commands {
            let mut command = redis::Cmd::new();
            for arg in args {
                command.arg(arg);
            }
            pipe.add_command(command);
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "The Redis connection is not available.".to_owned())?;
        conn.req_packed_commands(&pipe.get_packed_pipeline(), 0, commands.len())
            .map_err(server_error)
    }

    /// Lists the non-empty databases and always includes the saved database.
    pub fn databases(&self) -> Result<Vec<String>, String> {
        let info = match self.run(&[b"INFO".to_vec(), b"keyspace".to_vec()]) {
            Ok(info) => info,
            Err(_) => return Ok(vec![format!("db{}", self.database)]),
        };
        let text = redis_values::string(&info);
        let mut names = text
            .lines()
            .filter_map(|line| {
                line.strip_prefix("db")
                    .and_then(|rest| rest.split_once(':').map(|(n, _)| format!("db{n}")))
            })
            .collect::<Vec<_>>();
        if names.is_empty() {
            names.push("db0".into());
        }
        let saved = format!("db{}", self.database);
        if !names.contains(&saved) {
            names.push(saved);
        }
        names.sort_by_key(|name| {
            name.strip_prefix("db")
                .and_then(|n| n.parse::<u32>().ok())
                .unwrap_or(u32::MAX)
        });
        names.dedup();
        Ok(names)
    }

    /// Lists keys with SCAN and a bounded examination budget.
    pub fn keys(&self, filter: &str, limit: usize) -> Result<DbTableList, String> {
        let pattern = redis_command::filter_pattern(filter);
        let cap = limit.min(MAX_NODE_ITEMS);
        let start = Instant::now();
        let mut cursor = b"0".to_vec();
        let mut names = Vec::new();
        let mut examined = 0usize;
        let mut more = false;
        while names.len() < cap && examined < 200_000 && start.elapsed() < Duration::from_secs(2) {
            let (next, keys) = self.scan_keys_page(&cursor, &pattern)?;
            cursor = next;
            examined = examined.saturating_add(500);
            for key in keys {
                if names.len() >= cap {
                    more = true;
                    break;
                }
                names.push(match key {
                    Value::BulkString(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                    other => redis_values::string(&other),
                });
            }
            if cursor == b"0" {
                break;
            }
        }
        more |= cursor != b"0";
        // SCAN may name a key twice; that is not a key left out.
        names.sort();
        names.dedup();
        let typed = self.types(&names)?;
        Ok(DbTableList {
            tables: typed
                .into_iter()
                .map(|(name, kind)| DbTable { name, kind })
                .collect(),
            more,
        })
    }

    fn scan_keys_page(
        &self,
        cursor: &[u8],
        pattern: &str,
    ) -> Result<(Vec<u8>, Vec<Value>), String> {
        let reply = self.run(&[
            b"SCAN".to_vec(),
            cursor.to_vec(),
            b"MATCH".to_vec(),
            pattern.as_bytes().to_vec(),
            b"COUNT".to_vec(),
            b"500".to_vec(),
        ])?;
        let Value::Array(mut parts) = reply else {
            return Ok((b"0".to_vec(), Vec::new()));
        };
        if parts.len() != 2 {
            return Ok((b"0".to_vec(), Vec::new()));
        }
        let found = parts.pop().unwrap_or(Value::Nil);
        let next = redis_values::string(&parts[0]).into_bytes();
        Ok((next, crate::redis_read::array(found)))
    }

    fn types(&self, names: &[String]) -> Result<Vec<(String, String)>, String> {
        let mut pipe = redis::pipe();
        let text_names = names
            .iter()
            .filter(|name| !name.contains('\u{fffd}'))
            .collect::<Vec<_>>();
        for name in &text_names {
            pipe.cmd("TYPE").arg(name.as_str());
        }
        let replies: Vec<Value> = if text_names.is_empty() {
            Vec::new()
        } else {
            let mut conn = self
                .conn
                .lock()
                .map_err(|_| "The Redis connection is not available.".to_owned())?;
            pipe.query(&mut *conn).map_err(server_error)?
        };
        let mut typed = names
            .iter()
            .filter(|name| name.contains('\u{fffd}'))
            .cloned()
            .map(|name| (name, "not text".to_owned()))
            .collect::<Vec<_>>();
        typed.extend(
            text_names
                .into_iter()
                .zip(replies)
                .filter_map(|(name, value)| {
                    let kind = redis_values::string(&value);
                    (kind != "none").then(|| ((*name).clone(), kind))
                }),
        );
        typed.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(typed)
    }

    /// Reads type, time to live and bounded element count for a key.
    pub fn key_info(&self, key: &str) -> Result<RedisKeyInfo, String> {
        if key.contains('\u{fffd}') {
            return Err("This key's name is not text, so it cannot be opened here.".into());
        }
        let kind = RedisKind::from_name(&redis_values::string(
            &self.run(&[b"TYPE".to_vec(), key.as_bytes().to_vec()])?,
        ));
        if kind.name() == "none" {
            return Err("This key no longer exists. It may have expired.".into());
        }
        let ttl = self.run(&[b"PTTL".to_vec(), key.as_bytes().to_vec()])?;
        let ttl_ms = match ttl {
            Value::Int(ms) if ms >= 0 => Some(ms as u64),
            _ => None,
        };
        let length_command = match &kind {
            RedisKind::String => b"STRLEN" as &[u8],
            RedisKind::Hash => b"HLEN",
            RedisKind::List => b"LLEN",
            RedisKind::Set => b"SCARD",
            RedisKind::SortedSet => b"ZCARD",
            RedisKind::Stream => b"XLEN",
            RedisKind::Other(_) => {
                return Err(format!(
                    "This key holds a {} value, which Dawsha cannot show yet.",
                    kind.name()
                ))
            }
        };
        let length = match self.run(&[length_command.to_vec(), key.as_bytes().to_vec()])? {
            Value::Int(n) if n >= 0 => n as u64,
            _ => 0,
        };
        Ok(RedisKeyInfo {
            kind,
            ttl_ms,
            length,
        })
    }

    /// Builds editable metadata with every displayed column as its identifying key.
    pub fn edit_info(&self, key: &str) -> Result<EditInfo, String> {
        if key.contains('\u{fffd}') {
            return Err("This key's name is not text, so it cannot be opened here.".into());
        }
        let kind = RedisKind::from_name(&redis_values::string(
            &self.run(&[b"TYPE".to_vec(), key.as_bytes().to_vec()])?,
        ));
        if kind.name() == "none" {
            return Err("This key no longer exists. It may have expired.".into());
        }
        if kind == RedisKind::Stream {
            return Ok(EditInfo {
                schema: format!("db{}", self.database),
                table: key.into(),
                key: Vec::new(),
                columns: Vec::new(),
                reason: Some("Entries of a stream cannot be changed here.".into()),
            });
        }
        let columns = match &kind {
            RedisKind::String => vec!["value"],
            RedisKind::Hash => vec!["field", "value"],
            RedisKind::List => vec!["index", "value"],
            RedisKind::Set => vec!["member"],
            RedisKind::SortedSet => vec!["member", "score"],
            _ => return Err("This Redis value cannot be changed here.".into()),
        }
        .into_iter()
        .map(str::to_owned)
        .map(|name| EditColumn {
            kind: if name == "score" { "float" } else { "text" }.into(),
            type_name: kind.name().to_owned(),
            auto: name == "index",
            read_only: name == "index",
            name,
            nullable: false,
            has_default: false,
        })
        .collect::<Vec<_>>();
        Ok(EditInfo {
            schema: format!("db{}", self.database),
            table: key.into(),
            key: columns.iter().map(|column| column.name.clone()).collect(),
            columns,
            reason: None,
        })
    }

    /// Reads a key into a bounded grid.
    pub fn preview(&self, key: &str, limit: usize) -> Result<(QueryResult, RedisKeyInfo), String> {
        let started = Instant::now();
        let info = self.key_info(key)?;
        let cap = limit.min(500);
        let (columns, rows, truncated) = self.preview_rows(key, &info, cap, started)?;
        let result = QueryResult {
            columns,
            row_count: rows.len(),
            truncated,
            rows,
            ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            affected: None,
            origin: None,
        };
        Ok((result, info))
    }

    fn preview_rows(
        &self,
        key: &str,
        info: &RedisKeyInfo,
        cap: usize,
        started: Instant,
    ) -> Result<Grid, String> {
        match &info.kind {
            RedisKind::String => self.string_preview(key, info.length),
            RedisKind::Hash => self.scan_preview(key, "HSCAN", "field", cap, started),
            RedisKind::Set => self.scan_preview(key, "SSCAN", "member", cap, started),
            RedisKind::SortedSet => self.sorted_preview(key, cap),
            RedisKind::List => self.list_preview(key, cap, info.length),
            RedisKind::Stream => self.stream_preview(key, cap),
            RedisKind::Other(_) => Err(format!(
                "This key holds a {} value, which Dawsha cannot show yet.",
                info.kind.name()
            )),
        }
    }

    fn string_preview(&self, key: &str, length: u64) -> Result<Grid, String> {
        let bytes = self.run(&[
            b"GETRANGE".to_vec(),
            key.as_bytes().to_vec(),
            b"0".to_vec(),
            b"16383".to_vec(),
        ])?;
        let cell = match bytes {
            Value::BulkString(bytes) if length > 16_384 => redis_values::cut_cell(&bytes, length),
            Value::BulkString(bytes) => redis_values::bytes_cell(&bytes),
            value => redis_values::cell(&value),
        };
        Ok((vec!["value".into()], vec![vec![cell]], false))
    }

    fn list_preview(&self, key: &str, cap: usize, length: u64) -> Result<Grid, String> {
        let value = self.run(&[
            b"LRANGE".to_vec(),
            key.as_bytes().to_vec(),
            b"0".to_vec(),
            cap.saturating_sub(1).to_string().into_bytes(),
        ])?;
        let rows = crate::redis_read::array(value)
            .into_iter()
            .take(cap)
            .enumerate()
            .map(|(index, item)| vec![Json::from(index as u64), redis_values::cell(&item)])
            .collect();
        Ok((
            vec!["index".into(), "value".into()],
            rows,
            length as usize > cap,
        ))
    }

    fn sorted_preview(&self, key: &str, cap: usize) -> Result<Grid, String> {
        let value = self.run(&[
            b"ZRANGE".to_vec(),
            key.as_bytes().to_vec(),
            b"0".to_vec(),
            cap.saturating_sub(1).to_string().into_bytes(),
            b"WITHSCORES".to_vec(),
        ])?;
        crate::redis_read::reply_rows(&[b"ZRANGE".to_vec(), b"WITHSCORES".to_vec()], value, cap)
    }

    fn stream_preview(&self, key: &str, cap: usize) -> Result<Grid, String> {
        let value = self.run(&[
            b"XREVRANGE".to_vec(),
            key.as_bytes().to_vec(),
            b"+".to_vec(),
            b"-".to_vec(),
            b"COUNT".to_vec(),
            cap.to_string().into_bytes(),
        ])?;
        crate::redis_read::reply_rows(&[b"XREVRANGE".to_vec()], value, cap)
    }

    fn scan_preview(
        &self,
        key: &str,
        command: &str,
        column: &str,
        cap: usize,
        started: Instant,
    ) -> Result<Grid, String> {
        let mut cursor = b"0".to_vec();
        let mut values = Vec::new();
        let mut seen = Vec::new();
        let mut dropped = false;
        while values.len() < cap && started.elapsed() < Duration::from_secs(2) {
            let (next, items) = self.scan_preview_page(key, command, &cursor, cap)?;
            cursor = next;
            dropped |= append_scan_items(items, command == "HSCAN", cap, &mut seen, &mut values);
            if cursor == b"0" {
                break;
            }
        }
        let more = cursor != b"0" || dropped;
        let columns = if command == "HSCAN" {
            vec![column.into(), "value".into()]
        } else {
            vec![column.into()]
        };
        Ok((columns, values, more))
    }

    fn scan_preview_page(
        &self,
        key: &str,
        command: &str,
        cursor: &[u8],
        cap: usize,
    ) -> Result<(Vec<u8>, Vec<Value>), String> {
        let reply = self.run(&[
            command.as_bytes().to_vec(),
            key.as_bytes().to_vec(),
            cursor.to_vec(),
            b"COUNT".to_vec(),
            cap.to_string().into_bytes(),
        ])?;
        let Value::Array(mut parts) = reply else {
            return Ok((b"0".to_vec(), Vec::new()));
        };
        if parts.len() != 2 {
            return Ok((b"0".to_vec(), Vec::new()));
        }
        let items = parts.pop().unwrap_or(Value::Nil);
        Ok((
            redis_values::string(&parts[0]).into_bytes(),
            crate::redis_read::array(items),
        ))
    }

    fn validate_query_size(&self, args: &[Vec<u8>]) -> Result<(), String> {
        let name = args.first().ok_or("Write one Redis command.")?;
        if ["HGETALL", "HKEYS", "HVALS", "SMEMBERS"]
            .iter()
            .any(|whole| name.eq_ignore_ascii_case(whole.as_bytes()))
        {
            let key = args.get(1).ok_or("This command needs a key.")?;
            let command: &[u8] = if name.eq_ignore_ascii_case(b"SMEMBERS") {
                b"SCARD"
            } else {
                b"HLEN"
            };
            let count = match self.run(&[command.to_vec(), key.clone()])? {
                Value::Int(count) if count > 0 => count as u64,
                _ => 0,
            };
            if count > 1000 {
                return Err(format!("This key has {count} fields. Use HSCAN."));
            }
        }
        crate::redis_size::check(self, args)
    }
}

fn append_scan_items(
    items: Vec<Value>,
    pairs: bool,
    cap: usize,
    seen: &mut Vec<Value>,
    rows: &mut Vec<Vec<Json>>,
) -> bool {
    let mut dropped = false;
    let entries = if pairs {
        items
            .chunks(2)
            .map(|pair| pair.to_vec())
            .collect::<Vec<_>>()
    } else {
        items.into_iter().map(|item| vec![item]).collect()
    };
    for entry in entries {
        let Some(first) = entry.first() else {
            continue;
        };
        if seen.contains(first) {
            continue;
        }
        if rows.len() >= cap {
            dropped = true;
            continue;
        }
        seen.push(first.clone());
        if pairs {
            if let Some(value) = entry.get(1) {
                rows.push(vec![redis_values::cell(first), redis_values::cell(value)]);
            }
        } else {
            rows.push(vec![redis_values::cell(first)]);
        }
    }
    dropped
}

impl Driver for RedisClient {
    fn query(&self, text: &str, options: RunOptions) -> Result<QueryResult, String> {
        let args = redis_command::parse(text)?;
        match redis_command::classify(&args) {
            RedisClass::Refused(reason) => return Err(reason.into()),
            RedisClass::Write if options.read_only => {
                return Err("This connection is read only.".into())
            }
            _ => {}
        }
        self.validate_query_size(&args)?;
        let started = Instant::now();
        let value = self.run(&args)?;
        let cap = options.max_rows.min(MAX_RESULT_ROWS);
        let (columns, rows, truncated) = crate::redis_read::reply_rows(&args, value, cap)?;
        Ok(QueryResult {
            row_count: rows.len(),
            truncated,
            columns,
            rows,
            ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            affected: None,
            origin: None,
        })
    }
    fn explain(&self, _sql: &str) -> Result<QueryResult, String> {
        Err("Redis has no query plan.".into())
    }
    fn close(&self) -> Result<(), String> {
        Ok(())
    }
}

fn loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host == "::1"
        || host == "[::1]"
        || host.strip_prefix("127.").is_some_and(|rest| {
            rest.split('.').count() == 3 && rest.split('.').all(|part| part.parse::<u8>().is_ok())
        })
}
fn connect_error(error: RedisError) -> String {
    if error.kind() == ErrorKind::AuthenticationFailed {
        return "The server refused the user name or password. Check them and try again.".into();
    }
    if error.kind() == ErrorKind::Io {
        return "The Redis server did not answer. Check the host, the port and that it is running."
            .into();
    }
    "The Redis connection could not be opened.".into()
}

fn server_detail(code: &str, detail: Option<&str>) -> String {
    let text = std::iter::once(code)
        .chain(detail.into_iter().flat_map(str::split_whitespace))
        .collect::<Vec<_>>()
        .join(" ");
    text.chars()
        .filter(|ch| !ch.is_control())
        .take(200)
        .collect()
}

pub(crate) fn server_value_error(value: &Value) -> Option<String> {
    let Value::ServerError(error) = value else {
        return None;
    };
    Some(server_detail(error.code(), error.details()))
}

fn server_error(error: RedisError) -> String {
    if let Some(code) = error.code() {
        let detail = error.detail();
        if code == "WRONGPASS" || code == "NOAUTH" {
            return "The server refused the user name or password. Check them and try again."
                .into();
        }
        if code == "NOPERM" {
            return "The server does not allow this command for this user.".into();
        }
        if code == "MOVED" {
            return "This is a Redis Cluster node. Cluster is not supported yet.".into();
        }
        return server_detail(code, detail);
    }
    match error.kind() {
        ErrorKind::Io => {
            "The Redis server did not answer. Check the host, the port and that it is running."
                .into()
        }
        _ => "The Redis server could not complete the request.".into(),
    }
}
