//! Checks SQL statement boundaries and builds safe Explain statements.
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

fn scrub(sql: &str) -> Result<String, String> {
    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0 {
            return Err("The statement contains a null character.".into());
        }
        if bytes[i..].starts_with(b"--") {
            while i < bytes.len() && bytes[i] != b'\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            if bytes[i..].starts_with(b"/*!") {
                return Err("Executable comments are not allowed.".into());
            }
            i += 2;
            while i + 1 < bytes.len() && !bytes[i..].starts_with(b"*/") {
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
        if bytes[i] == b'\'' || bytes[i] == b'"' || bytes[i] == b'`' || bytes[i] == b'[' {
            let open = bytes[i];
            let close = if open == b'[' { b']' } else { open };
            out.push(' ');
            i += 1;
            while i < bytes.len() {
                if bytes[i] == close {
                    if i + 1 < bytes.len() && bytes[i + 1] == close && close != b']' {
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
        if bytes[i] == b'$' {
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
pub fn is_write_statement(sql: &str) -> bool {
    if sql.contains("\\'") || sql.contains("\\\"") {
        return true;
    }
    let Ok(plain) = scrub(sql) else {
        return true;
    };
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
        if lead == "PRAGMA"
            && (part.contains('=')
                || part.contains('(') && !tokens.iter().any(|w| READ_PRAGMAS.contains(&w.as_str())))
        {
            return true;
        }
    }
    false
}

/// Whether `sql` is a plain SELECT from one table, whose rows are that table's rows one for one.
pub fn is_single_table_select(sql: &str) -> bool {
    let Ok(plain) = scrub(sql) else {
        return false;
    };
    let tokens = words(plain.trim_end_matches([' ', ';', '\n']));
    let refused = [
        "UNION",
        "INTERSECT",
        "EXCEPT",
        "JOIN",
        "GROUP",
        "HAVING",
        "DISTINCT",
        "OVER",
        "INTO",
        "WINDOW",
        "APPLY",
        "PIVOT",
        "UNPIVOT",
        "WITH",
    ];
    !plain.trim_end().trim_end_matches(';').contains(';')
        && tokens.first().is_some_and(|w| w == "SELECT")
        && tokens.iter().any(|w| w == "FROM")
        && !tokens.iter().any(|w| refused.contains(&w.as_str()))
}

/// Names the data or schema operation that caused the write policy to require confirmation.
pub fn change_kind(sql: &str) -> String {
    let Ok(plain) = scrub(sql) else {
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
    let body = sql
        .trim()
        .trim_end_matches(|c: char| c == ';' || c.is_whitespace())
        .trim();
    if body.is_empty() {
        return Err("Write a statement to explain.".into());
    }
    let plain = scrub(body)?;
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
    if !["SELECT", "WITH", "VALUES", "TABLE"].contains(&lead) || is_write_statement(body) {
        return Err("Only a SELECT query can be explained, so the plan never changes data.".into());
    }
    Ok(match engine {
        Engine::Postgres => format!("EXPLAIN (FORMAT TEXT) {body}"),
        Engine::Mysql => format!("EXPLAIN {body}"),
        Engine::Sqlite => format!("EXPLAIN QUERY PLAN {body}"),
        Engine::SqlServer => body.to_owned(),
        Engine::MongoDb => String::new(),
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
