//! Whether an agent's statement may run without the person. An allowlist: only text the small tokenizer below fully
//! understands, made of words and function calls known to be harmless, runs. Everything else waits.
use crate::{sql_policy::is_write_statement, types::Engine};

/// Words that make a statement something other than one plain read.
const DENIED: &[&str] = &[
    "add",
    "alter",
    "analyze",
    "attach",
    "backup",
    "begin",
    "bulk",
    "call",
    "checkpoint",
    "close",
    "cluster",
    "commit",
    "copy",
    "create",
    "dbcc",
    "deallocate",
    "declare",
    "delete",
    "deny",
    "detach",
    "disable",
    "discard",
    "do",
    "drop",
    "dumpfile",
    "enable",
    "exec",
    "execute",
    "explain",
    "for",
    "goto",
    "grant",
    "holdlock",
    "if",
    "import",
    "insert",
    "into",
    "kill",
    "listen",
    "load",
    "lock",
    "merge",
    "move",
    "notify",
    "opendatasource",
    "openquery",
    "openrowset",
    "openxml",
    "outfile",
    "paglock",
    "pragma",
    "prepare",
    "print",
    "raiserror",
    "readcommittedlock",
    "readtext",
    "receive",
    "reconfigure",
    "refresh",
    "reindex",
    "release",
    "rename",
    "repeatableread",
    "reset",
    "restore",
    "return",
    "revert",
    "revoke",
    "rollback",
    "rowlock",
    "save",
    "savepoint",
    "send",
    "serializable",
    "set",
    "setuser",
    "shutdown",
    "tablock",
    "tablockx",
    "throw",
    "tran",
    "transaction",
    "truncate",
    "unlisten",
    "update",
    "updatetext",
    "updlock",
    "use",
    "vacuum",
    "waitfor",
    "while",
    "writetext",
    "xlock",
];
/// Words a bracket may follow that are not function calls, and type names after AS.
const KEYWORDS: &[&str] = &[
    "all",
    "and",
    "any",
    "apply",
    "as",
    "between",
    "by",
    "case",
    "cube",
    "distinct",
    "else",
    "except",
    "exists",
    "filter",
    "from",
    "group",
    "having",
    "in",
    "intersect",
    "interval",
    "is",
    "join",
    "lateral",
    "like",
    "materialized",
    "not",
    "on",
    "or",
    "over",
    "partition",
    "rollup",
    "select",
    "sets",
    "some",
    "then",
    "top",
    "union",
    "using",
    "values",
    "when",
    "where",
    "within",
];
const TYPES: &[&str] = &[
    "char",
    "datetime2",
    "decimal",
    "float",
    "nchar",
    "numeric",
    "nvarchar",
    "varchar",
];
const FUNCTIONS: &[&str] = &[
    "abs",
    "avg",
    "cast",
    "ceil",
    "ceiling",
    "coalesce",
    "concat",
    "count",
    "cume_dist",
    "dense_rank",
    "first_value",
    "floor",
    "lag",
    "last_value",
    "lead",
    "length",
    "lower",
    "ltrim",
    "max",
    "min",
    "mod",
    "nth_value",
    "ntile",
    "nullif",
    "percent_rank",
    "power",
    "rank",
    "replace",
    "round",
    "row_number",
    "rtrim",
    "sign",
    "sqrt",
    "substr",
    "substring",
    "sum",
    "trim",
    "upper",
];
const SQL_SERVER: &[&str] = &[
    "charindex",
    "concat_ws",
    "convert",
    "dateadd",
    "datediff",
    "datename",
    "datepart",
    "day",
    "eomonth",
    "format",
    "getdate",
    "iif",
    "isnull",
    "json_query",
    "json_value",
    "left",
    "len",
    "month",
    "right",
    "string_agg",
    "sysdatetime",
    "try_cast",
    "try_convert",
    "year",
];
const SQLITE: &[&str] = &[
    "date",
    "datetime",
    "group_concat",
    "ifnull",
    "iif",
    "instr",
    "json_array_length",
    "json_extract",
    "json_type",
    "julianday",
    "printf",
    "strftime",
    "time",
    "total",
    "typeof",
];
const POSTGRES: &[&str] = &[
    "age",
    "array_agg",
    "concat_ws",
    "date_part",
    "date_trunc",
    "extract",
    "json_agg",
    "json_array_length",
    "json_extract_path_text",
    "jsonb_agg",
    "jsonb_array_length",
    "jsonb_extract_path_text",
    "left",
    "now",
    "position",
    "right",
    "split_part",
    "string_agg",
    "strpos",
    "to_char",
    "to_date",
];
const MYSQL: &[&str] = &[
    "concat_ws",
    "curdate",
    "date_add",
    "date_format",
    "date_sub",
    "datediff",
    "day",
    "group_concat",
    "if",
    "ifnull",
    "instr",
    "json_extract",
    "json_unquote",
    "left",
    "month",
    "now",
    "right",
    "str_to_date",
    "year",
];

#[derive(Debug, PartialEq, Eq)]
enum Token {
    /// A bare ASCII word, in lower case.
    Word(String),
    /// A quoted name, in lower case.
    Name(String),
    /// A string literal or a number.
    Value,
    Mark(char),
}

/// Names of the server's own tables and schemas, which hold paths, hosts and logins.
fn system(name: &str) -> bool {
    let schemas = ["sys", "mysql", "performance_schema"];
    schemas.contains(&name) || name.starts_with("pg_") || name.starts_with("pragma_")
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// The rest of a string literal; `''` is the only escape.
fn literal(chars: &mut Chars<'_>) -> Option<Token> {
    let mut held = String::new();
    loop {
        let next = chars.next()?;
        if next == '\'' && chars.next_if_eq(&'\'').is_none() {
            // SQLite takes a string for a table's name.
            return (!system(&held)).then_some(Token::Value);
        }
        held.push(next.to_ascii_lowercase());
    }
}

/// The rest of a quoted name, which holds nothing but letters, digits, `_`, plain spaces and `-`.
fn name(chars: &mut Chars<'_>, close: char) -> Option<Token> {
    let mut held = String::new();
    loop {
        let next = chars.next()?;
        if next == close {
            break;
        }
        if !(next.is_alphabetic() || next.is_ascii_digit() || matches!(next, '_' | ' ' | '-')) {
            return None;
        }
        held.push(next.to_ascii_lowercase());
    }
    let doubled = chars.peek() == Some(&close);
    (!doubled && !held.is_empty() && !system(&held)).then_some(Token::Name(held))
}

fn word(first: char, chars: &mut Chars<'_>) -> String {
    let mut held = first.to_ascii_lowercase().to_string();
    while let Some(next) = chars.next_if(|c| c.is_ascii_alphanumeric() || *c == '_') {
        held.push(next.to_ascii_lowercase());
    }
    held
}

/// Digits, one fraction and one exponent. Anything stuck to them is not understood.
fn number(first: char, chars: &mut Chars<'_>) -> Option<Token> {
    let mut held = first.to_string();
    while let Some(next) = chars.next_if(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_')) {
        held.push(next.to_ascii_lowercase());
    }
    let (digits, power) = held
        .split_once('e')
        .map_or((held.as_str(), None), |(a, b)| (a, Some(b)));
    let plain = |text: &str| text.chars().all(|c| c.is_ascii_digit() || c == '.');
    let power = power.is_none_or(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    (plain(digits) && power).then_some(Token::Value)
}

fn tokens(engine: Engine, sql: &str) -> Option<Vec<Token>> {
    let text = sql.replace("\r\n", "\n");
    let odd = |c: char| c == '\\' || (c.is_control() && c != '\n' && c != '\t');
    if text.chars().any(odd) {
        return None;
    }
    let brackets = matches!(engine, Engine::SqlServer | Engine::Sqlite);
    let mut chars = text.chars().peekable();
    let mut out: Vec<Token> = Vec::new();
    // Whether the last token ended right where the next character starts.
    let mut glued = false;
    while let Some(c) = chars.next() {
        if matches!(c, ' ' | '\n' | '\t') {
            glued = false;
            continue;
        }
        let token = match c {
            // A prefix glued to a quote changes what the string means; only N'' is plain.
            '\'' if glued => match out.pop() {
                Some(Token::Word(prefix)) if prefix == "n" => literal(&mut chars)?,
                Some(Token::Mark(mark)) if mark != '&' => {
                    out.push(Token::Mark(mark));
                    literal(&mut chars)?
                }
                _ => return None,
            },
            '\'' => literal(&mut chars)?,
            '"' | '`' => name(&mut chars, c)?,
            '[' if brackets => name(&mut chars, ']')?,
            '-' if chars.peek() == Some(&'-') => return None,
            '/' if chars.peek() == Some(&'*') => return None,
            ':' if engine == Engine::Postgres => {
                chars.next_if_eq(&':')?;
                Token::Mark(':')
            }
            '(' | ')' | ',' | '.' | '*' | '+' | '-' | '/' | '%' | '=' | '<' | '>' | '!' | '|' => {
                Token::Mark(c)
            }
            c if c.is_ascii_digit() => number(c, &mut chars)?,
            c if c.is_ascii_alphabetic() || c == '_' => Token::Word(word(c, &mut chars)),
            _ => return None,
        };
        glued = true;
        out.push(token);
    }
    Some(out)
}

fn call_is_known(engine: Engine, tokens: &[Token], at: usize) -> bool {
    let before = at.checked_sub(1).and_then(|at| tokens.get(at));
    // `WITH a (x) AS` names the columns of a, it calls nothing.
    let leads = |word: &str| before == Some(&Token::Word(word.into()));
    match tokens.get(at) {
        Some(Token::Word(_) | Token::Name(_)) if leads("with") || leads("recursive") => true,
        Some(Token::Name(_)) => false,
        Some(Token::Word(word)) => {
            let word = word.as_str();
            let own = match engine {
                Engine::SqlServer => SQL_SERVER,
                Engine::Sqlite => SQLITE,
                Engine::Postgres => POSTGRES,
                Engine::Mysql => MYSQL,
                Engine::MongoDb => &[],
                Engine::Redis => &[],
            };
            if before == Some(&Token::Mark('.')) {
                return false;
            }
            // A table hint; the words in it are looked at like any other.
            (word == "with" && engine == Engine::SqlServer)
                || KEYWORDS.contains(&word)
                || FUNCTIONS.contains(&word)
                || own.contains(&word)
                || (TYPES.contains(&word) && (leads("as") || before == Some(&Token::Mark(':'))))
        }
        _ => true,
    }
}

/// Whether a statement is certainly one plain read.
pub fn runs_without_asking(engine: Engine, sql: &str) -> bool {
    if engine == Engine::Redis {
        return crate::redis_command::class_of(sql) == crate::redis_command::RedisClass::Read;
    }
    let body = sql.trim();
    let body = body.strip_suffix(';').unwrap_or(body);
    if engine == Engine::MongoDb || is_write_statement(engine, body) {
        return false;
    }
    let Some(tokens) = tokens(engine, body) else {
        return false;
    };
    let lead = matches!(tokens.first(), Some(Token::Word(w)) if w == "select" || w == "with");
    lead && tokens.iter().enumerate().all(|(at, token)| {
        let allowed = match token {
            Token::Word(word) => {
                let call = tokens.get(at + 1) == Some(&Token::Mark('('));
                // `if(` is MySQL's function; a bare IF starts a SQL Server statement.
                let function = call && word == "if" && engine == Engine::Mysql;
                function || !(DENIED.contains(&word.as_str()) || system(word))
            }
            _ => true,
        };
        allowed
            && (tokens.get(at + 1) != Some(&Token::Mark('(')) || call_is_known(engine, &tokens, at))
    })
}
