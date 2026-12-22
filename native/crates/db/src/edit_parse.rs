//! Turns typed text into a cell value, and writes changes out as the SQL preview.
use crate::edit_apply::{build_statements, Change, EditColumn, EditInfo, Engine};
use serde_json::Value;

/// Longest text a cell edit accepts.
pub const MAX_EDIT_TEXT: usize = 16_384;

fn base_type(type_name: &str) -> (String, Option<u32>, Option<u32>) {
    let lower = type_name.to_ascii_lowercase();
    let unsigned = lower.replace("unsigned", "").replace("zerofill", "");
    let (name, args) = match unsigned.split_once('(') {
        Some((name, rest)) => (
            name.trim().to_owned(),
            rest.trim_end_matches(')').to_owned(),
        ),
        None => (unsigned.trim().to_owned(), String::new()),
    };
    let mut numbers = args.split(',').map(|n| n.trim().parse::<u32>().ok());
    (name, numbers.next().flatten(), numbers.next().flatten())
}

fn parse_int(column: &EditColumn, text: &str) -> Result<Value, String> {
    let whole = text.strip_prefix(['+', '-']).unwrap_or(text);
    if whole.is_empty() || !whole.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!(
            "{} is a {} column and takes a whole number. You typed \"{text}\".",
            column.name, column.type_name
        ));
    }
    text.parse::<i64>().map(Value::from).map_err(|_| {
        format!(
            "{} holds whole numbers up to {}. You typed {text}.",
            column.name,
            i64::MAX
        )
    })
}

fn parse_decimal(column: &EditColumn, text: &str) -> Result<Value, String> {
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(fraction) || body.ends_with('.') {
        return Err(format!(
            "{} takes a number like 12500.50. You typed \"{text}\".",
            column.name
        ));
    }
    let (_, precision, scale) = base_type(&column.type_name);
    if let Some(precision) = precision {
        let scale = scale.unwrap_or(0);
        let room = precision.saturating_sub(scale);
        let used = whole.trim_start_matches('0').len();
        if used > usize::try_from(room).unwrap_or(usize::MAX)
            || fraction.len() > usize::try_from(scale).unwrap_or(usize::MAX)
        {
            return Err(format!(
                "{} is {}: up to {room} digits before the point and {scale} after it. You typed \"{text}\".",
                column.name, column.type_name
            ));
        }
    }
    Ok(Value::String(text.trim_start_matches('+').to_owned()))
}

fn number(part: &str, length: usize) -> Option<u32> {
    (part.len() == length && part.chars().all(|c| c.is_ascii_digit()))
        .then(|| part.parse().ok())
        .flatten()
}

fn real_date(text: &str) -> bool {
    let mut parts = text.split('-');
    let (Some(y), Some(m), Some(d), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let (Some(y), Some(m), Some(d)) = (number(y, 4), number(m, 2), number(d, 2)) else {
        return false;
    };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    d >= 1 && d <= days
}

fn clock(text: &str) -> Option<String> {
    let (main, fraction) = text
        .split_once('.')
        .map_or((text, None), |(a, b)| (a, Some(b)));
    let parts: Vec<&str> = main.split(':').collect();
    let (h, m, s) = match parts.as_slice() {
        [h, m] => (number(h, 2)?, number(m, 2)?, 0),
        [h, m, s] => (number(h, 2)?, number(m, 2)?, number(s, 2)?),
        _ => return None,
    };
    let fraction_ok = fraction
        .is_none_or(|f| !f.is_empty() && f.len() <= 7 && f.chars().all(|c| c.is_ascii_digit()));
    (h < 24 && m < 60 && s < 60 && fraction_ok).then(|| {
        let seconds = if parts.len() == 2 { ":00" } else { "" };
        format!("{text}{seconds}")
    })
}

fn parse_temporal(column: &EditColumn, text: &str) -> Result<Value, String> {
    let (name, _, _) = base_type(&column.type_name);
    let fail = |example: &str| format!("{} expects {example}.", column.name);
    if column.kind == "date" {
        return real_date(text)
            .then(|| Value::from(text))
            .ok_or_else(|| fail("a date like 2026-12-16"));
    }
    if name.starts_with("time") && !name.starts_with("timestamp") {
        return clock(text)
            .map(Value::from)
            .ok_or_else(|| fail("a time like 09:30:00"));
    }
    let example = "a date and time like 2026-12-16 09:30:00";
    let (date, time) = text.split_once([' ', 'T']).unwrap_or((text, "00:00:00"));
    let zone_at = time.find(['Z', 'z', '+', '-']).unwrap_or(time.len());
    let (time, zone) = time.split_at(zone_at);
    let aware = ["offset", "tz", "with time zone"]
        .iter()
        .any(|mark| name.contains(mark));
    if !zone.is_empty() && !zone.eq_ignore_ascii_case("z") && !aware {
        return Err(format!(
            "{} is {}, which has no time zone. Remove the {zone}.",
            column.name, column.type_name
        ));
    }
    let time = clock(time.trim()).filter(|_| real_date(date));
    let time = time.ok_or_else(|| fail(example))?;
    let zone = match zone {
        "" => String::new(),
        _ if !aware => String::new(),
        "z" | "Z" => "+00:00".to_owned(),
        other => other.to_owned(),
    };
    Ok(Value::String(format!("{date} {time}{zone}")))
}

fn uuid_ok(text: &str) -> bool {
    let bare = text.trim_start_matches('{').trim_end_matches('}');
    let groups: Vec<&str> = bare.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(g, n)| g.len() == n && g.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Turns typed text into the value that will be written, or says what is wrong. Empty text is
/// NULL for every kind but text.
pub fn parse_cell(engine: Engine, column: &EditColumn, input: &str) -> Result<Value, String> {
    let name = &column.name;
    if column.kind == "other" {
        return Err(format!(
            "{name} is a {} column, which cannot be edited here.",
            column.type_name
        ));
    }
    if column.read_only {
        return Err(format!(
            "{name} is generated by the database and cannot be changed."
        ));
    }
    if input.chars().count() > MAX_EDIT_TEXT {
        return Err(format!("{name} is too long to save from here."));
    }
    let free = matches!(column.kind.as_str(), "text" | "json");
    let text = if free { input } else { input.trim() };
    if text.is_empty() && column.kind != "text" {
        return if column.nullable {
            Ok(Value::Null)
        } else {
            Err(format!("{name} cannot be empty. The column is NOT NULL."))
        };
    }
    match column.kind.as_str() {
        "int" => parse_int(column, text),
        "decimal" => parse_decimal(column, text),
        "float" => text
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(Value::from)
            .ok_or_else(|| format!("{name} takes a number. You typed \"{text}\".")),
        "bool" => match text.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "t" | "y" => Ok(Value::Bool(true)),
            "0" | "false" | "no" | "f" | "n" => Ok(Value::Bool(false)),
            _ => Err(format!("{name} is a yes or no column. Use 1 or 0.")),
        },
        "date" | "datetime" => parse_temporal(column, text),
        "uuid" => uuid_ok(text)
            .then(|| Value::String(text.replace(['{', '}'], "")))
            .ok_or_else(|| {
                format!("{name} expects a UUID like 123e4567-e89b-12d3-a456-426614174000.")
            }),
        "json" => serde_json::from_str::<Value>(text)
            .map(|_| Value::from(text))
            .map_err(|_| format!("{name} must be valid JSON.")),
        _ => {
            let (base, length, _) = base_type(&column.type_name);
            let limited = ["char", "text", "string", "clob", "name"]
                .iter()
                .any(|mark| base.contains(mark));
            let length = length.and_then(|n| usize::try_from(n).ok());
            match length {
                Some(max) if engine != Engine::Sqlite && limited && text.chars().count() > max => {
                    Err(format!(
                        "{name} holds at most {max} characters. You typed {}.",
                        text.chars().count()
                    ))
                }
                _ => Ok(Value::from(text)),
            }
        }
    }
}

fn literal(engine: Engine, value: &Value) -> String {
    match value {
        Value::Null => "NULL".into(),
        Value::Bool(v) if engine == Engine::Postgres => v.to_string(),
        Value::Bool(v) => u8::from(*v).to_string(),
        Value::Number(v) => v.to_string(),
        other => {
            let text = other
                .as_str()
                .map_or_else(|| other.to_string(), str::to_owned);
            let mut body = text.replace('\'', "''");
            if engine == Engine::Mysql {
                body = body.replace('\\', "\\\\");
            }
            let prefix = if engine == Engine::SqlServer { "N" } else { "" };
            format!("{prefix}'{body}'")
        }
    }
}

/// The statement as it is shown before saving, with each value written in place. Never executed.
pub fn preview_statement(
    engine: Engine,
    info: &EditInfo,
    change: &Change,
) -> Result<String, String> {
    let statements = build_statements(engine, info, std::slice::from_ref(change))?;
    let statement = statements
        .first()
        .ok_or_else(|| "There is nothing to run.".to_owned())?;
    let mut params = statement.params.iter();
    let mut out = String::new();
    let mut quoted: Option<char> = None;
    let mut chars = statement.sql.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(close) = quoted {
            out.push(c);
            if c == close {
                quoted = None;
            }
            continue;
        }
        let placeholder = matches!(
            (engine, c),
            (Engine::Mysql | Engine::Sqlite, '?')
                | (Engine::Postgres, '$')
                | (Engine::SqlServer, '@')
        );
        if placeholder {
            while chars.peek().is_some_and(|n| n.is_ascii_alphanumeric()) {
                chars.next();
            }
            if let Some(value) = params.next() {
                out.push_str(&literal(engine, value));
            }
            continue;
        }
        quoted = match c {
            '"' => Some('"'),
            '`' => Some('`'),
            '[' => Some(']'),
            _ => None,
        };
        out.push(c);
    }
    out.push(';');
    Ok(out)
}
