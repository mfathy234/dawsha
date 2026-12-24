//! Reads a SELECT far enough to know whether its rows are the rows of one table, one for one.

/// One token of a statement; comments and spaces are dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A bare word.
    Word(String),
    /// A quoted name.
    Name(String),
    /// A string literal.
    Text,
    /// Any other character.
    Mark(char),
}

impl Token {
    fn is(&self, word: &str) -> bool {
        matches!(self, Token::Word(w) if w.eq_ignore_ascii_case(word))
    }
}

/// Words that make a result something other than one table's rows.
const REFUSED: &[&str] = &[
    "union",
    "intersect",
    "except",
    "join",
    "group",
    "having",
    "distinct",
    "over",
    "into",
    "window",
    "apply",
    "pivot",
    "unpivot",
    "with",
];
/// Words that end the table named after FROM.
const CLAUSES: &[&str] = &["where", "order", "limit", "offset", "fetch", "top"];
/// Bare words that are values, not columns.
const VALUES: &[&str] = &[
    "null",
    "true",
    "false",
    "current_date",
    "current_time",
    "current_timestamp",
];

fn quoted(chars: &mut std::str::Chars<'_>, close: char) -> Option<String> {
    let mut out = String::new();
    loop {
        let next = chars.next()?;
        if next != close {
            out.push(next);
        } else if close != ']' && chars.clone().next() == Some(close) {
            chars.next();
            out.push(close);
        } else {
            return Some(out);
        }
    }
}

/// The tokens of one statement, or `None` when a string or comment is left open.
fn tokens(sql: &str) -> Option<Vec<Token>> {
    let mut chars = sql.chars();
    let mut out = Vec::new();
    loop {
        let rest = chars.as_str();
        let Some(c) = chars.next() else {
            break;
        };
        if rest.starts_with("--") {
            chars = rest.find('\n').map_or("", |at| &rest[at..]).chars();
        } else if rest.starts_with("/*") {
            let end = rest.get(2..)?.find("*/")?;
            chars = rest.get(end.checked_add(4)?..)?.chars();
        } else if c == '\'' {
            quoted(&mut chars, '\'')?;
            out.push(Token::Text);
        } else if c == '"' || c == '`' || c == '[' {
            let close = if c == '[' { ']' } else { c };
            out.push(Token::Name(quoted(&mut chars, close)?));
        } else if c.is_alphanumeric() || c == '_' {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
                .unwrap_or(rest.len());
            out.push(Token::Word(rest.get(..end)?.to_owned()));
            chars = rest.get(end..)?.chars();
        } else if !c.is_whitespace() {
            out.push(Token::Mark(c));
        }
    }
    while out.last() == Some(&Token::Mark(';')) {
        out.pop();
    }
    Some(out)
}

/// The select list and everything after FROM of a plain SELECT from one table.
fn split(tokens: &[Token]) -> Option<(&[Token], &[Token])> {
    let (first, rest) = tokens.split_first()?;
    let refused = |t: &Token| REFUSED.iter().any(|word| t.is(word));
    let locks = rest.windows(2).any(|pair| {
        pair[0].is("for")
            && ["update", "share", "xml", "json"]
                .iter()
                .any(|w| pair[1].is(w))
    });
    if !first.is("select") || locks || rest.iter().any(|t| refused(t) || *t == Token::Mark(';')) {
        return None;
    }
    let from = rest.iter().position(|t| t.is("from"))?;
    Some((rest.get(..from)?, rest.get(from.checked_add(1)?..)?))
}

fn table_clause(after: &[Token]) -> &[Token] {
    let end = after
        .iter()
        .position(|t| CLAUSES.iter().any(|word| t.is(word)))
        .unwrap_or(after.len());
    after.get(..end).unwrap_or_default()
}

/// The table after FROM: its schema if written, its name and its alias.
fn table_name(clause: &[Token]) -> Option<(Option<&str>, &str, Option<&str>)> {
    let mut parts = Vec::new();
    let mut at = 0;
    loop {
        parts.push(word(clause.get(at)?)?);
        at += 1;
        if clause.get(at) != Some(&Token::Mark('.')) {
            break;
        }
        at += 1;
    }
    let mut tail = clause.get(at..)?;
    if tail.first().is_some_and(|t| t.is("as")) {
        tail = tail.get(1..)?;
    }
    let alias = match tail {
        [] => None,
        [one] => Some(word(one)?),
        _ => return None,
    };
    match parts.as_slice() {
        [table] => Some((None, *table, alias)),
        [.., schema, table] => Some((Some(*schema), *table, alias)),
        [] => None,
    }
}

fn word(token: &Token) -> Option<&str> {
    match token {
        Token::Word(w) | Token::Name(w) => Some(w),
        _ => None,
    }
}

/// Whether `sql` is a plain SELECT from one table, whose rows are that table's rows one for one.
pub fn is_single_table_select(sql: &str) -> bool {
    tokens(sql).is_some_and(|all| {
        split(&all).is_some_and(|(_, after)| table_name(table_clause(after)).is_some())
    })
}

/// Whether one item of a select list is `*`, `q.*`, a column name or `q.name`.
fn plain_item(item: &[Token], qualifiers: &[&str]) -> bool {
    let column = |t: &Token| match t {
        Token::Word(w) => !VALUES.iter().any(|v| w.eq_ignore_ascii_case(v)),
        Token::Name(_) | Token::Mark('*') => true,
        _ => false,
    };
    match item {
        [one] => column(one),
        [from, Token::Mark('.'), one] => {
            column(one)
                && word(from).is_some_and(|q| qualifiers.iter().any(|k| k.eq_ignore_ascii_case(q)))
        }
        _ => false,
    }
}

/// The table of a SQLite SELECT that names only its own columns, none renamed or computed.
/// SQLite cannot say where a result column came from here, so nothing else is accepted.
pub fn sqlite_source(sql: &str) -> Option<String> {
    let all = tokens(sql)?;
    let (list, after) = split(&all)?;
    let (schema, table, alias) = table_name(table_clause(after))?;
    if schema.is_some_and(|s| !s.eq_ignore_ascii_case("main")) {
        return None;
    }
    let qualifiers = [table, alias.unwrap_or(table)];
    list.split(|t| *t == Token::Mark(','))
        .all(|item| plain_item(item, &qualifiers))
        .then(|| table.to_owned())
}
