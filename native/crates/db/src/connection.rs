//! Parses and validates database connection input before a driver opens it.
use crate::connection_parse::{blank, default_port};
pub use crate::connection_parse::{parse_connection_string, ParsedConnection};
use crate::types::Engine;
use std::path::{Component, Path, PathBuf};

/// Untrusted connection form accepted from the application boundary.
#[derive(Clone, PartialEq, Eq)]
pub struct ConnectionInput {
    /// Display name.
    pub name: String,
    /// Selected database engine.
    pub engine: Engine,
    /// Whether fields come from a pasted string.
    pub mode_string: bool,
    /// Server host.
    pub host: String,
    /// Server port.
    pub port: u16,
    /// Database name.
    pub database: String,
    /// SQLite file path.
    pub file: String,
    /// Login name.
    pub user: String,
    /// Login password.
    pub password: String,
    /// TLS setting.
    pub ssl: bool,
    /// Read-only setting.
    pub read_only: bool,
    /// Pasted connection string.
    pub connection_string: String,
    /// SQL Server integrated authentication.
    pub auth_windows: bool,
}

/// Never shows what it holds: it has secrets.
impl std::fmt::Debug for ConnectionInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ConnectionInput(..)")
    }
}

/// Driver-ready connection fields.
#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedConnection {
    /// Selected engine.
    pub engine: Engine,
    /// Server host.
    pub host: String,
    /// Server port.
    pub port: u16,
    /// Database name.
    pub database: String,
    /// SQLite file path.
    pub file: String,
    /// Login name.
    pub user: String,
    /// Login password.
    pub password: String,
    /// TLS setting.
    pub ssl: bool,
    /// Read-only setting.
    pub read_only: bool,
    /// Original MongoDB URI, if selected.
    pub connection_string: String,
    /// SQL Server integrated authentication.
    pub auth_windows: bool,
}

/// Never shows what it holds: it has secrets.
impl std::fmt::Debug for ResolvedConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ResolvedConnection(..)")
    }
}

fn valid_database(name: &str) -> bool {
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || " .$@#:-_".contains(c))
}
fn contained(path: &Path, roots: &[PathBuf]) -> bool {
    let normalized = normalize(path);
    roots.iter().any(|root| {
        let base = normalize(root);
        if cfg!(windows) {
            normalized
                .to_string_lossy()
                .to_lowercase()
                .starts_with(&format!(
                    "{}\\",
                    base.to_string_lossy()
                        .trim_end_matches(['\\', '/'])
                        .to_lowercase()
                ))
                || normalized
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&base.to_string_lossy())
        } else {
            normalized.starts_with(base)
        }
    })
}
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolves fields, applies Dawsha 1 compatible validation, and confines SQLite paths to supplied roots.
pub fn resolve_connection(
    input: &ConnectionInput,
    allowed_roots: &[PathBuf],
) -> Result<ResolvedConnection, String> {
    let parsed = if input.mode_string {
        parse_connection_string(input.engine, &input.connection_string)?
    } else {
        let mut p = blank();
        p.host = input.host.clone();
        p.port = input.port;
        p.database = input.database.clone();
        p.file = input.file.clone();
        p.user = input.user.clone();
        p.password = input.password.clone();
        p.ssl = input.ssl;
        p.auth_windows = input.auth_windows;
        p
    };
    if input.name.trim().is_empty() || input.name.chars().count() > 44 || input.name.contains('\0')
    {
        return Err("Give the connection a name of up to 44 characters.".into());
    }
    if input.engine == Engine::Sqlite {
        let p = Path::new(&parsed.file);
        if !p.is_absolute() || parsed.file.len() > 1024 || parsed.file.contains('\0') {
            return Err(if cfg!(target_os = "macos") {
                "Use the full path of the database file, such as /Users/me/store.db."
            } else {
                "Use the full path of the database file, such as C:\\Data\\store.db."
            }
            .into());
        }
        if !contained(p, allowed_roots) {
            return Err("The SQLite database file must be inside an allowed folder.".into());
        }
        return Ok(ResolvedConnection {
            engine: input.engine,
            host: String::new(),
            port: 0,
            database: String::new(),
            file: parsed.file,
            user: String::new(),
            password: String::new(),
            ssl: false,
            read_only: input.read_only,
            connection_string: String::new(),
            auth_windows: false,
        });
    }
    if parsed.host.is_empty()
        || parsed.host.len() > 253
        || !parsed
            .host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".:-[]_".contains(c))
    {
        return Err("Enter a valid host name or address.".into());
    }
    let port = if parsed.port == 0 {
        default_port(input.engine)
    } else {
        parsed.port
    };
    if !(1..=65535).contains(&port) {
        return Err("The port must be a number from 1 to 65535.".into());
    }
    if parsed.database.chars().count() > 128 || !valid_database(&parsed.database) {
        return Err("The database name has characters that are not allowed.".into());
    }
    if input.engine == Engine::Redis
        && !parsed.database.is_empty()
        && parsed.database.parse::<u16>().is_err()
    {
        return Err("The database number must be a whole number, such as 0.".into());
    }
    if input.engine == Engine::Postgres && parsed.database.is_empty() {
        return Err("Enter the database name.".into());
    }
    if input.engine == Engine::SqlServer && parsed.auth_windows && parsed.user.is_empty() {
        return Err("Windows authentication needs the Windows account, written as DOMAIN\\user, and its password.".into());
    }
    Ok(ResolvedConnection {
        engine: input.engine,
        host: parsed.host,
        port,
        database: parsed.database,
        file: String::new(),
        user: parsed.user,
        password: parsed.password,
        ssl: parsed.ssl || input.ssl,
        read_only: input.read_only,
        connection_string: if input.engine == Engine::MongoDb && input.mode_string {
            input.connection_string.clone()
        } else {
            String::new()
        },
        auth_windows: parsed.auth_windows,
    })
}
