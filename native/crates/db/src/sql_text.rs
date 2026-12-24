//! Picks the statement to run out of an editor, and writes the starting query of a table.
use crate::edit_apply::{quote_ident, Engine};

/// The statements of `sql` as byte ranges, split at semicolons outside quotes and comments.
pub fn split_statements(sql: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = sql.char_indices().peekable();
    let mut quote: Option<char> = None;
    let mut line_comment = false;
    let mut block_comment = false;
    let mut push = |from: usize, to: usize| {
        if let Some(raw) = sql.get(from..to) {
            let text = raw.trim();
            if !text.is_empty() {
                let lead = raw.len() - raw.trim_start().len();
                out.push((from + lead, from + lead + text.len()));
            }
        }
    };
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map(|(_, n)| *n);
        if line_comment {
            line_comment = c != '\n';
        } else if block_comment {
            if c == '*' && next == Some('/') {
                chars.next();
                block_comment = false;
            }
        } else if let Some(close) = quote {
            if c == close {
                if next == Some(close) && close != ']' {
                    chars.next();
                } else {
                    quote = None;
                }
            }
        } else {
            match c {
                '-' if next == Some('-') => line_comment = true,
                '/' if next == Some('*') => {
                    chars.next();
                    block_comment = true;
                }
                '\'' | '"' | '`' => quote = Some(c),
                '[' => quote = Some(']'),
                ';' => {
                    push(start, at);
                    start = at + 1;
                }
                _ => {}
            }
        }
    }
    push(start, sql.len());
    out
}

/// The statement the cursor (a byte offset) is in, or the nearest one before it.
pub fn statement_at(sql: &str, offset: usize) -> String {
    let all = split_statements(sql);
    all.iter()
        .find(|(from, to)| offset >= *from && offset <= to + 1)
        .or_else(|| all.iter().rev().find(|(_, to)| *to <= offset))
        .or_else(|| all.first())
        .and_then(|(from, to)| sql.get(*from..*to))
        .unwrap_or_default()
        .to_owned()
}

/// The query a new tab starts with on a table.
pub fn preview_sql(engine: Engine, schema: &str, table: &str, limit: usize) -> String {
    let target = if engine == Engine::Sqlite || (engine == Engine::Mysql && schema.is_empty()) {
        quote_ident(engine, table)
    } else {
        format!(
            "{}.{}",
            quote_ident(engine, schema),
            quote_ident(engine, table)
        )
    };
    if engine == Engine::SqlServer {
        format!("SELECT TOP {limit} *\nFROM {target};\n")
    } else {
        format!("SELECT *\nFROM {target}\nLIMIT {limit};\n")
    }
}
