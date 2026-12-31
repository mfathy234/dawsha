//! Checks SQL statement boundaries and builds safe Explain statements.
pub use crate::select::is_single_table_select;
use crate::types::Engine;

const WRITES: &[&str] = &[
    "INSERT", "UPDATE", "DELETE", "MERGE", "DROP", "ALTER", "CREATE", "TRUNCATE", "GRANT",
    "REVOKE", "INTO", "EXEC", "EXECUTE", "CALL", "USE", "SET", "DBCC", "KILL", "BACKUP", "RESTORE",
    "SHUTDOWN", "DENY",
];
const SAFE: &[&str] = &[
    "SELECT", "WITH", "SHOW", "DESCRIBE", "DESC", "EXPLAIN", "VALUES", "TABLE", "PRAGMA",
];
const READ_PRAGMAS: &[&str] = &[
    "TABLE_INFO",
    "TABLE_XINFO",
    "TABLE_LIST",
    "INDEX_LIST",
    "INDEX_INFO",
    "INDEX_XINFO",
    "FOREIGN_KEY_LIST",
    "DATABASE_LIST",
    "COLLATION_LIST",
];

/// A carriage return that ends a line for one reader and not for another.
fn lone_return(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .enumerate()
        .any(|(at, byte)| *byte == b'\r' && bytes.get(at + 1) != Some(&b'\n'))
}

/// Whether a line comment starts here. MySQL wants a space after `--`, and has `#` as well.
fn line_comment(rest: &[u8], mysql: bool) -> bool {
    if !mysql {
        return rest.starts_with(b"--");
    }
    let spaced = rest
        .get(2)
        .is_none_or(|b| b.is_ascii_whitespace() || b.is_ascii_control());
    rest.starts_with(b"#") || (rest.starts_with(b"--") && spaced)
}

/// The statement's words and semicolons, without comments and quoted text, read the way `engine` reads it.
fn scrub(engine: Engine, sql: &str) -> Result<String, String> {
    let mysql = engine == Engine::Mysql;
    // `[name]` is a quoted name for these two; elsewhere the bracket is an array and hides nothing.
    let names = matches!(engine, Engine::SqlServer | Engine::Sqlite);
    let bytes = sql.as_bytes();
    if lone_return(bytes) {
        return Err("The statement has a line break of an unknown kind.".into());
    }
    let mut out = String::with_capacity(sql.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0 {
            return Err("The statement contains a null character.".into());
        }
        if line_comment(&bytes[i..], mysql) {
            while i < bytes.len() && bytes[i] != b'\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            if bytes[i..].starts_with(b"/*!") || bytes[i..].starts_with(b"/*M!") {
                return Err("Executable comments are not allowed.".into());
            }
            i += 2;
            while i + 1 < bytes.len() && !bytes[i..].starts_with(b"*/") {
                if bytes[i..].starts_with(b"/*") {
                    return Err("The statement has a comment inside a comment.".into());
                }
                out.push(' ');
                i += 1;
            }
            if i + 1 >= bytes.len() {
                return Err("The statement has an unfinished comment.".into());
            }
            i += 2;
            out.push(' ');
            continue;
        }
        if bytes[i] == b'\'' || bytes[i] == b'"' || bytes[i] == b'`' || (names && bytes[i] == b'[')
        {
            let open = bytes[i];
            let close = if open == b'[' { b']' } else { open };
            // Only SQL Server writes `]` inside a bracketed name as `]]`.
            let doubles = open != b'[' || engine == Engine::SqlServer;
            out.push(' ');
            i += 1;
            while i < bytes.len() {
                if bytes[i] == close {
                    if doubles && i + 1 < bytes.len() && bytes[i + 1] == close {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if engine == Engine::Postgres && bytes[i] == b'$' {
            let mut end = i + 1;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b'$' {
                let tag = &sql[i..=end];
                if let Some(rel) = sql[end + 1..].find(tag) {
                    out.push(' ');
                    i = end + 1 + rel + tag.len();
                    continue;
                }
                return Err("The statement has an unfinished string.".into());
            }
        }
        if bytes[i] == b';' {
            out.push(';');
        } else if bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' {
            out.push(char::from(bytes[i]));
        } else {
            out.push(' ');
        }
        i += 1;
    }
    Ok(out)
}
fn words(plain: &str) -> Vec<String> {
    plain
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase)
        .collect()
}

/// Returns whether a statement might change data, structure, or session state.
pub fn is_write_statement(engine: Engine, sql: &str) -> bool {
    if engine == Engine::Redis {
        return matches!(
            crate::redis_command::class_of(sql),
            crate::redis_command::RedisClass::Write
        );
    }
    if sql.contains("\\'") || sql.contains("\\\"") {
        return true;
    }
    scrub(engine, sql).map_or(true, |plain| writes(&plain, sql))
}

fn writes(plain: &str, sql: &str) -> bool {
    for part in plain.split(';') {
        let tokens = words(part);
        let Some(lead) = tokens.first() else {
            continue;
        };
        if !SAFE.contains(&lead.as_str()) {
            return true;
        }
        if ["SELECT", "WITH", "EXPLAIN", "VALUES", "TABLE"].contains(&lead.as_str())
            && tokens.iter().any(|w| WRITES.contains(&w.as_str()))
        {
            return true;
        }
        // The scrubbed words keep neither `=` nor `(`, so the statement itself is asked.
        if lead == "PRAGMA"
            && (sql.contains('=')
                || sql.contains('(') && !tokens.iter().any(|w| READ_PRAGMAS.contains(&w.as_str())))
        {
            return true;
        }
    }
    false
}

/// Names the data or schema operation that caused the write policy to require confirmation.
pub fn change_kind(engine: Engine, sql: &str) -> String {
    let Ok(plain) = scrub(engine, sql) else {
        return "Statement".into();
    };
    let tokens = words(&plain);
    let Some(word) = tokens
        .iter()
        .find(|token| WRITES.contains(&token.as_str()))
        .or_else(|| tokens.first())
    else {
        return "Statement".into();
    };
    match word.as_str() {
        "INSERT" => "Insert",
        "UPDATE" => "Update",
        "DELETE" => "Delete",
        "MERGE" => "Merge",
        "CREATE" => "Create",
        "ALTER" => "Alter",
        "DROP" => "Drop",
        "TRUNCATE" => "Truncate",
        "GRANT" | "REVOKE" | "DENY" => "Permission change",
        "EXEC" | "EXECUTE" | "CALL" => "Procedure call",
        "INTO" => "Data change",
        "SET" | "USE" | "PRAGMA" => "Database setting",
        "SELECT" | "WITH" => "Data change",
        value => value,
    }
    .into()
}

/// Produces the engine-specific plan statement only for one read statement.
pub fn explain_sql(engine: Engine, sql: &str) -> Result<String, String> {
    if sql.len() > 200_000 || sql.contains('\0') {
        return Err("The statement is too long to explain.".into());
    }
    if engine == Engine::MongoDb {
        return Err("Execution plans are available for SQL connections.".into());
    }
    if engine == Engine::Redis {
        return Err("Redis has no query plan.".into());
    }
    let body = sql
        .trim()
        .trim_end_matches(|c: char| c == ';' || c.is_whitespace())
        .trim();
    if body.is_empty() {
        return Err("Write a statement to explain.".into());
    }
    let plain = scrub(engine, body)?;
    if plain.contains(';') {
        return Err(
            "Explain one statement at a time. Select a single statement, then try again.".into(),
        );
    }
    let tokens = words(&plain);
    let lead = tokens.first().map(String::as_str).unwrap_or("");
    if lead == "EXPLAIN" {
        return Err("This is already an EXPLAIN statement. Run it normally.".into());
    }
    if !["SELECT", "WITH", "VALUES", "TABLE"].contains(&lead) || is_write_statement(engine, body) {
        return Err("Only a SELECT query can be explained, so the plan never changes data.".into());
    }
    Ok(match engine {
        Engine::Postgres => format!("EXPLAIN (FORMAT TEXT) {body}"),
        Engine::Mysql => format!("EXPLAIN {body}"),
        Engine::Sqlite => format!("EXPLAIN QUERY PLAN {body}"),
        Engine::SqlServer => body.to_owned(),
        Engine::MongoDb => String::new(),
        Engine::Redis => String::new(),
    })
}

/// Formats server failures in the style used by each database driver.
pub fn server_message(
    engine: Engine,
    message: &str,
    code: Option<&str>,
    number: Option<u32>,
    level: Option<u8>,
    state: Option<u8>,
    detail: Option<&str>,
) -> String {
    if engine == Engine::Redis {
        let code = code.unwrap_or("");
        let lower = message.to_ascii_lowercase();
        if code == "WRONGPASS" || code == "NOAUTH" {
            return "The server refused the user name or password. Check them and try again."
                .into();
        }
        if code == "NOPERM" {
            return "The server does not allow this command for this user.".into();
        }
        if code == "MOVED" || lower.starts_with("moved ") {
            return "This is a Redis Cluster node. Cluster is not supported yet.".into();
        }
        return "The Redis server could not complete the request.".into();
    }
    if engine == Engine::SqlServer {
        if let Some(number) = number {
            return format!(
                "Msg {number}, Level {}, State {}: {}",
                level.unwrap_or(16),
                state.unwrap_or(1),
                message
            );
        }
    }
    if engine == Engine::Mysql {
        if let Some(number) = number {
            return format!("Error {number}: {message}");
        }
    }
    if let Some(code) = code.filter(|c| {
        c.len() == 5
            && c.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    }) {
        return format!(
            "{}{} (SQLSTATE {code})",
            message,
            detail.map(|d| format!(" {d}")).unwrap_or_default()
        );
    }
    message.split_whitespace().collect::<Vec<_>>().join(" ")
}
