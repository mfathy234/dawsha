//! Whether an agent's statement may run without the person. Stricter than the write policy: whatever it cannot read for
//! certain waits.
use crate::{sql_policy::is_write_statement, types::Engine};

const DENIED: &[&str] = &[
    "attach",
    "begin",
    "benchmark",
    "checkpoint",
    "commit",
    "copy",
    "declare",
    "detach",
    "disable",
    "dumpfile",
    "edit",
    "enable",
    "fts3_tokenizer",
    "get_lock",
    "holdlock",
    "load",
    "load_extension",
    "load_file",
    "lock",
    "lo_export",
    "lo_import",
    "master_pos_wait",
    "nextval",
    "opendatasource",
    "openquery",
    "openrowset",
    "openxml",
    "outfile",
    "paglock",
    "raiserror",
    "readcommittedlock",
    "readfile",
    "reconfigure",
    "release_lock",
    "repeatableread",
    "revert",
    "rollback",
    "rowlock",
    "savepoint",
    "serializable",
    "set_config",
    "setval",
    "shutdown",
    "sleep",
    "tablock",
    "tablockx",
    "updatetext",
    "updlock",
    "waitfor",
    "writefile",
    "writetext",
    "xlock",
];
const DENIED_START: &[&str] = &[
    "cursor_to_",
    "dblink",
    "pg_advisory",
    "pg_cancel",
    "pg_create",
    "pg_drop",
    "pg_logical",
    "pg_ls_",
    "pg_notify",
    "pg_promote",
    "pg_read_",
    "pg_reload",
    "pg_rotate",
    "pg_sleep",
    "pg_stat_file",
    "pg_switch",
    "pg_terminate",
    "pg_try_advisory",
    "query_to_",
    "sp_",
    "xp_",
];

/// The statement without its comments and quoted text, keeping quoted names. `None` when it cannot be told apart.
fn bare(engine: Engine, sql: &str) -> Option<String> {
    let mut out = String::with_capacity(sql.len());
    let mut chars = sql.chars().peekable();
    let brackets = matches!(engine, Engine::SqlServer | Engine::Sqlite);
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                while chars.next()? != '\'' {}
                out.push(' ');
            }
            '-' if chars.peek() == Some(&'-') => {
                // MySQL reads "--1" as two minus signs, not as a comment.
                chars.next();
                if engine == Engine::Mysql && !chars.peek().is_none_or(|next| next.is_whitespace())
                {
                    return None;
                }
                while chars.next().is_some_and(|next| next != '\n') {}
                out.push(' ');
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                loop {
                    let next = chars.next()?;
                    // Some engines nest comments and some do not.
                    if last == '/' && next == '*' {
                        return None;
                    }
                    if last == '*' && next == '/' {
                        break;
                    }
                    last = next;
                }
                out.push(' ');
            }
            '#' if engine == Engine::Mysql => return None,
            '"' | '`' | '[' if c != '[' || brackets => {
                let close = if c == '[' { ']' } else { c };
                out.push(' ');
                loop {
                    let next = chars.next()?;
                    if next == close {
                        break;
                    }
                    out.push(next);
                }
                out.push(' ');
            }
            '$' if engine == Engine::Postgres => return None,
            other => out.push(other),
        }
    }
    Some(out)
}

fn denied(words: &[&str]) -> bool {
    let locking = words.windows(2).any(|pair| {
        matches!(
            pair,
            ["for", "share" | "key" | "no" | "update"] | ["next", "value"]
        )
    });
    locking
        || words.iter().any(|word| {
            DENIED.contains(word) || DENIED_START.iter().any(|start| word.starts_with(start))
        })
}

/// Whether a statement is certainly one plain read.
pub fn runs_without_asking(engine: Engine, sql: &str) -> bool {
    let body = sql
        .trim()
        .trim_end_matches(|c: char| c == ';' || c.is_whitespace());
    let lower = body.to_ascii_lowercase();
    if engine == Engine::MongoDb || is_write_statement(body) || lower.contains("u&") {
        return false;
    }
    let Some(plain) = bare(engine, &lower) else {
        return false;
    };
    if plain.contains(';') {
        return false;
    }
    let words: Vec<&str> = plain
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .collect();
    let lead = words.first().copied().unwrap_or_default();
    let reads = match engine {
        Engine::SqlServer => matches!(lead, "select" | "with"),
        Engine::Sqlite => matches!(lead, "select" | "with" | "values" | "explain" | "pragma"),
        _ => matches!(
            lead,
            "select" | "with" | "values" | "table" | "show" | "describe" | "desc" | "explain"
        ),
    };
    reads && !denied(&words)
}
