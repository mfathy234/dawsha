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

/// Two words that start a clause together come first.
const CLAUSES: &[&str] = &[
    "LEFT JOIN",
    "LEFT OUTER JOIN",
    "RIGHT JOIN",
    "INNER JOIN",
    "CROSS JOIN",
    "UNION ALL",
    "GROUP BY",
    "ORDER BY",
    "UNION",
    "JOIN",
    "FROM",
    "WHERE",
    "HAVING",
    "LIMIT",
];

/// A long statement written on one line, with each of its outer clauses on a line of its own. Only spaces become line
/// breaks. Text that is short, already in lines, or holds a comment or an unusual quote stays as it is.
pub fn in_lines(sql: &str) -> String {
    let odd = ["\n", "\\", "--", "/*", "#", "$"];
    if sql.chars().count() < 60 || odd.iter().any(|mark| sql.contains(mark)) {
        return sql.to_owned();
    }
    let mut out = String::with_capacity(sql.len());
    let (mut depth, mut close, mut joined) = (0_i32, None, false);
    for (at, c) in sql.char_indices() {
        if let Some(end) = close {
            if c == end {
                close = None;
            }
            out.push(c);
            continue;
        }
        match c {
            '\'' | '"' | '`' => close = Some(c),
            '[' => close = Some(']'),
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        let clause = (c == ' ' && depth == 0)
            .then(|| CLAUSES.iter().find(|clause| starts(&sql[at + 1..], clause)))
            .flatten();
        // The JOIN of LEFT JOIN stays beside its LEFT.
        let second = joined && matches!(clause, Some(&"JOIN"));
        if c == ' ' {
            joined = clause.map_or(joined, |clause| clause.ends_with(" JOIN"));
        }
        out.push(if clause.is_some() && !second { '\n' } else { c });
    }
    out
}

fn starts(text: &str, clause: &str) -> bool {
    text.get(..clause.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(clause))
        && text[clause.len()..].starts_with([' ', '('])
}
