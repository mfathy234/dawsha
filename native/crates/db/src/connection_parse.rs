//! Parses database-specific connection string formats.
use crate::types::Engine;

/// Parsed fields from a pasted connection string.
#[derive(Clone, PartialEq, Eq)]
pub struct ParsedConnection {
    /// Server host name or address.
    pub host: String,
    /// Server port, with zero meaning the engine default was not specified.
    pub port: u16,
    /// Database name.
    pub database: String,
    /// SQLite file path.
    pub file: String,
    /// Login name.
    pub user: String,
    /// Login password.
    pub password: String,
    /// Whether TLS was requested.
    pub ssl: bool,
    /// Whether SQL Server integrated authentication was requested.
    pub auth_windows: bool,
}

/// Never shows what it holds: it has secrets.
impl std::fmt::Debug for ParsedConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ParsedConnection(..)")
    }
}

/// Returns an empty set of parsed fields for connection resolution.
pub(super) fn blank() -> ParsedConnection {
    ParsedConnection {
        host: String::new(),
        port: 0,
        database: String::new(),
        file: String::new(),
        user: String::new(),
        password: String::new(),
        ssl: false,
        auth_windows: false,
    }
}
fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(a), Some(b)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(a * 16 + b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
fn truthy(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "true"
            | "yes"
            | "1"
            | "require"
            | "required"
            | "verify-ca"
            | "verify-full"
            | "verify_ca"
            | "verify_identity"
            | "sspi"
    )
}
/// Returns the standard port for a server engine.
pub(super) fn default_port(engine: Engine) -> u16 {
    match engine {
        Engine::Postgres => 5432,
        Engine::SqlServer => 1433,
        Engine::Mysql => 3306,
        Engine::MongoDb => 27017,
        Engine::Redis => 6379,
        Engine::Sqlite => 0,
    }
}

fn split_host_port(value: &str, comma: bool) -> (String, String) {
    if value.starts_with('[') {
        if let Some(end) = value.find(']') {
            return (
                value[1..end].to_owned(),
                value
                    .get(end + 1..)
                    .and_then(|s| s.strip_prefix(':'))
                    .unwrap_or("")
                    .to_owned(),
            );
        }
    }
    let sep = if comma { ',' } else { ':' };
    if let Some((host, port)) = value.rsplit_once(sep) {
        if !host.is_empty()
            && !port.is_empty()
            && port.bytes().all(|b| b.is_ascii_digit())
            && (comma || !host.contains(':'))
        {
            return (host.to_owned(), port.to_owned());
        }
    }
    (value.to_owned(), String::new())
}
fn parse_url(engine: Engine, raw: &str) -> Result<ParsedConnection, String> {
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| "The connection string is not a valid URL.".to_owned())?;
    let allowed = match engine {
        Engine::Postgres => ["postgres", "postgresql"].as_slice(),
        Engine::SqlServer => ["sqlserver", "mssql"].as_slice(),
        Engine::Mysql => ["mysql"].as_slice(),
        Engine::MongoDb => ["mongodb", "mongodb+srv"].as_slice(),
        Engine::Redis => ["redis", "rediss"].as_slice(),
        Engine::Sqlite => [].as_slice(),
    };
    if !allowed.iter().any(|s| scheme.eq_ignore_ascii_case(s)) {
        return Err("This is not a connection string for the selected database type.".into());
    }
    let mut out = blank();
    let (authority, tail) = rest.split_once('/').unwrap_or((rest, ""));
    let authority = authority.split('#').next().unwrap_or("");
    let (userinfo, hosts) = authority
        .rsplit_once('@')
        .map_or(("", authority), |(u, h)| (u, h));
    if !userinfo.is_empty() {
        let (u, p) = userinfo.split_once(':').unwrap_or((userinfo, ""));
        out.user = decode(u);
        out.password = decode(p);
    }
    let host = hosts.split(',').next().unwrap_or("");
    let (h, p) = split_host_port(host, false);
    out.host = decode(&h);
    if !p.is_empty() {
        out.port = p
            .parse()
            .map_err(|_| "The port must be a number from 1 to 65535.".to_owned())?;
    }
    let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
    out.database = decode(path.split('#').next().unwrap_or(""));
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let key = decode(k).to_ascii_lowercase();
        let value = decode(v);
        if ["sslmode", "ssl", "tls", "ssl-mode", "encrypt"].contains(&key.as_str())
            && truthy(&value)
        {
            out.ssl = true;
        }
        if key == "database" && out.database.is_empty() {
            out.database = value;
        }
    }
    if scheme.eq_ignore_ascii_case("mongodb+srv") {
        out.ssl = true;
    }
    if scheme.eq_ignore_ascii_case("rediss") {
        out.ssl = true;
    }
    Ok(out)
}
fn parse_pairs(raw: &str) -> ParsedConnection {
    let mut pairs = std::collections::BTreeMap::new();
    for part in raw.split(';') {
        if let Some((k, v)) = part.split_once('=') {
            if !k.trim().is_empty() {
                pairs.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
    }
    let get = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| pairs.get(*k))
            .cloned()
            .unwrap_or_default()
    };
    let server = get(&[
        "server",
        "data source",
        "host",
        "address",
        "addr",
        "network address",
    ])
    .trim_start_matches("tcp:")
    .trim_start_matches("np:")
    .to_owned();
    let (host, embedded) = split_host_port(&server, server.contains(','));
    let mut out = blank();
    out.host = host;
    out.port = get(&["port"]).parse().unwrap_or(0);
    if out.port == 0 && !embedded.is_empty() {
        out.port = embedded.parse().unwrap_or(0);
    }
    out.database = get(&["database", "initial catalog"]);
    out.user = get(&["user id", "uid", "user", "username"]);
    out.password = get(&["password", "pwd"]);
    out.ssl = truthy(&get(&["encrypt", "ssl mode", "sslmode", "ssl"]));
    out.auth_windows = truthy(&get(&["trusted_connection", "integrated security"]));
    out
}

/// Parses PostgreSQL, SQL Server, MySQL, MongoDB, and SQLite connection string forms.
pub fn parse_connection_string(engine: Engine, input: &str) -> Result<ParsedConnection, String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err("Paste a connection string.".into());
    }
    if engine == Engine::Sqlite {
        let path = raw
            .strip_prefix("sqlite:///")
            .or_else(|| {
                raw.get(..10)
                    .filter(|s| s.eq_ignore_ascii_case("sqlite:/// "))
                    .map(|_| &raw[10..])
            })
            .unwrap_or(raw);
        let path = path
            .strip_prefix("Data Source=")
            .or_else(|| {
                path.get(..11)
                    .filter(|s| s.eq_ignore_ascii_case("data source"))
                    .and_then(|_| path.split_once('=').map(|(_, v)| v.trim()))
            })
            .unwrap_or(path)
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        if path.is_empty() {
            return Err("Add the path of the database file.".into());
        }
        let mut out = blank();
        out.file = path.to_owned();
        return Ok(out);
    }
    let mut out = if raw.contains("://") {
        parse_url(engine, raw)?
    } else {
        parse_pairs(raw)
    };
    if out.host.is_empty() {
        return Err("The connection string has no server.".into());
    }
    if out.port == 0 {
        out.port = default_port(engine);
    }
    if engine == Engine::Redis && !out.database.is_empty() && out.database.parse::<u16>().is_err() {
        return Err("The database number must be a whole number, such as 0.".into());
    }
    Ok(out)
}
