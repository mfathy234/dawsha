//! PostgreSQL row streaming and value conversions.
use crate::types::{DbCell, Origin, QueryResult, RunOptions, MAX_CELL_CHARS, MAX_RESULT_ROWS};
use fallible_iterator::FallibleIterator;
use postgres::{
    types::{FromSql, Json, Kind, ToSql, Type},
    Client, Row,
};
use serde_json::Value;
use std::time::Instant;
pub(super) fn stream_query(
    client: &mut Client,
    sql: &str,
    options: RunOptions,
    started: Instant,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<QueryResult, String> {
    let statement = client.prepare(sql).map_err(|e| match e.code() {
        Some(state) => format!("{e} (SQLSTATE {})", state.code()),
        None => e.to_string(),
    })?;
    let columns = statement
        .columns()
        .iter()
        .map(|c| c.name().to_owned())
        .collect::<Vec<_>>();
    let sources = statement
        .columns()
        .iter()
        .map(|c| c.table_oid().zip(c.column_id()))
        .collect::<Vec<_>>();
    let mut iter = client
        .query_raw(&statement, std::iter::empty::<&(dyn ToSql + Sync)>())
        .map_err(|e| e.to_string())?;
    if columns.is_empty() {
        while iter.next().map_err(|e| e.to_string())?.is_some() {}
        let affected = iter.rows_affected().unwrap_or(0);
        return Ok(QueryResult {
            columns,
            rows: Vec::new(),
            row_count: 0,
            truncated: false,
            ms: millis(started),
            affected: Some(affected),
            origin: None,
        });
    }
    let cap = options.max_rows.clamp(1, MAX_RESULT_ROWS);
    let mut rows = Vec::new();
    let mut budget = 5 * 1024 * 1024usize;
    let mut truncated = false;
    loop {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("The query was cancelled.".into());
        }
        let Some(row) = iter.next().map_err(|e| {
            if e.code().is_some_and(|c| c.code() == "57014") {
                "The query took too long and was stopped.".into()
            } else {
                e.to_string()
            }
        })?
        else {
            break;
        };
        if rows.len() >= cap {
            truncated = true;
            break;
        }
        let cells = row_values(&row);
        let cost = cells.iter().map(cell_size).sum::<usize>();
        if cost > budget {
            truncated = true;
            break;
        }
        budget -= cost;
        rows.push(cells);
    }
    drop(iter);
    let origin = crate::sql_policy::is_single_table_select(sql)
        .then(|| origin(client, &sources))
        .flatten();
    Ok(QueryResult {
        row_count: rows.len(),
        columns,
        rows,
        truncated,
        ms: millis(started),
        affected: None,
        origin,
    })
}
/// Names the table and columns the result's column ids point at; `None` when it cannot.
fn origin(client: &mut Client, sources: &[Option<(u32, i16)>]) -> Option<Origin> {
    let table = sources.iter().flatten().next()?.0;
    if sources.iter().flatten().any(|(oid, _)| *oid != table) {
        return None;
    }
    let rows = client
        .query(
            "SELECT a.attnum, a.attname::text, n.nspname::text, c.relname::text \
             FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid \
             JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE c.oid = $1 AND a.attnum > 0 AND NOT a.attisdropped",
            &[&table],
        )
        .ok()?;
    let mut names = std::collections::HashMap::new();
    for row in &rows {
        let number: i16 = row.try_get(0).ok()?;
        let name: String = row.try_get(1).ok()?;
        let schema: String = row.try_get(2).ok()?;
        let relation: String = row.try_get(3).ok()?;
        names.insert(number, (schema, relation, name));
    }
    let columns = sources
        .iter()
        .map(|source| source.and_then(|(_, number)| names.get(&number).cloned()))
        .collect::<Vec<_>>();
    Origin::of(&columns)
}
pub(super) fn row_values(row: &Row) -> Vec<DbCell> {
    row.columns()
        .iter()
        .enumerate()
        .map(|(i, c)| pg_cell(row, i, c.type_()))
        .collect()
}
fn pg_cell(row: &Row, i: usize, kind: &Type) -> DbCell {
    if *kind == Type::BOOL {
        return row
            .try_get::<_, Option<bool>>(i)
            .ok()
            .flatten()
            .map(Value::Bool)
            .unwrap_or(Value::Null);
    }
    if *kind == Type::INT2 {
        return row
            .try_get::<_, Option<i16>>(i)
            .ok()
            .flatten()
            .map(Value::from)
            .unwrap_or(Value::Null);
    }
    if *kind == Type::INT4 {
        return row
            .try_get::<_, Option<i32>>(i)
            .ok()
            .flatten()
            .map(Value::from)
            .unwrap_or(Value::Null);
    }
    if *kind == Type::INT8 {
        return row
            .try_get::<_, Option<i64>>(i)
            .ok()
            .flatten()
            .map(Value::from)
            .unwrap_or(Value::Null);
    }
    if *kind == Type::FLOAT8 {
        return row
            .try_get::<_, Option<f64>>(i)
            .ok()
            .flatten()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .unwrap_or(Value::Null);
    }
    if *kind == Type::BYTEA {
        return row
            .try_get::<_, Option<Vec<u8>>>(i)
            .ok()
            .flatten()
            .map(|v| Value::String(format!("<binary {} bytes>", v.len())))
            .unwrap_or(Value::Null);
    }
    match kind.name() {
        "numeric" => {
            return row
                .try_get::<_, Option<PgNumeric>>(i)
                .ok()
                .flatten()
                .map(|v| Value::String(v.0))
                .unwrap_or(Value::Null)
        }
        "date" => {
            return row
                .try_get::<_, Option<chrono::NaiveDate>>(i)
                .ok()
                .flatten()
                .map(|v| Value::String(v.to_string()))
                .unwrap_or(Value::Null)
        }
        "time" => {
            return row
                .try_get::<_, Option<chrono::NaiveTime>>(i)
                .ok()
                .flatten()
                .map(|v| Value::String(v.to_string()))
                .unwrap_or(Value::Null)
        }
        "timestamp" => {
            return row
                .try_get::<_, Option<chrono::NaiveDateTime>>(i)
                .ok()
                .flatten()
                .map(|v| Value::String(v.format("%Y-%m-%dT%H:%M:%S%.3f").to_string()))
                .unwrap_or(Value::Null)
        }
        "timestamptz" => {
            return row
                .try_get::<_, Option<chrono::DateTime<chrono::Utc>>>(i)
                .ok()
                .flatten()
                .map(|v| Value::String(v.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)))
                .unwrap_or(Value::Null)
        }
        "json" | "jsonb" => {
            return row
                .try_get::<_, Option<Json<Value>>>(i)
                .ok()
                .flatten()
                .map(|v| clipped(Value::String(v.0.to_string())))
                .unwrap_or(Value::Null)
        }
        "uuid" => {
            return row
                .try_get::<_, Option<PgUuid>>(i)
                .ok()
                .flatten()
                .map(|v| Value::String(v.0))
                .unwrap_or(Value::Null)
        }
        _ => {}
    }
    match row.try_get::<_, Option<PgOther>>(i) {
        Ok(Some(PgOther(value))) => clipped(value),
        Ok(None) => Value::Null,
        Err(_) => unreadable(kind),
    }
}
/// What a cell of a type this app cannot read shows: never blank, which would look like an empty value.
fn unreadable(kind: &Type) -> Value {
    Value::String(format!("<{}>", kind.name()))
}
/// A value of any type without an arm of its own.
struct PgOther(Value);
impl<'a> FromSql<'a> for PgOther {
    fn from_sql(
        kind: &Type,
        raw: &'a [u8],
    ) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
        Ok(Self(
            other_value(kind, raw).unwrap_or_else(|| unreadable(kind)),
        ))
    }
    fn accepts(_: &Type) -> bool {
        true
    }
}
fn other_value(kind: &Type, raw: &[u8]) -> Option<Value> {
    match kind.kind() {
        Kind::Array(_) => return list(kind, raw).map(Value::String),
        Kind::Domain(inner) => return other_value(inner, raw),
        Kind::Enum(_) => return utf8(raw),
        _ => {}
    }
    Some(match kind.name() {
        "bool" => Value::Bool(*raw.first()? != 0),
        "int2" => Value::from(i16::from_be_bytes(raw.try_into().ok()?)),
        "int4" => Value::from(i32::from_be_bytes(raw.try_into().ok()?)),
        "int8" => Value::from(i64::from_be_bytes(raw.try_into().ok()?)),
        "oid" | "xid" | "cid" => Value::from(u32::from_be_bytes(raw.try_into().ok()?)),
        "float4" => {
            let number = f32::from_be_bytes(raw.try_into().ok()?).to_string();
            serde_json::from_str(&number).unwrap_or(Value::String(number))
        }
        "float8" => {
            let number = f64::from_be_bytes(raw.try_into().ok()?);
            serde_json::Number::from_f64(number)
                .map_or_else(|| Value::String(number.to_string()), Value::Number)
        }
        "numeric" => Value::String(PgNumeric::from_sql(kind, raw).ok()?.0),
        "uuid" => Value::String(PgUuid::from_sql(kind, raw).ok()?.0),
        "date" => Value::String(chrono::NaiveDate::from_sql(kind, raw).ok()?.to_string()),
        "time" => Value::String(chrono::NaiveTime::from_sql(kind, raw).ok()?.to_string()),
        "timestamp" => stamp(chrono::NaiveDateTime::from_sql(kind, raw).ok()?),
        "timestamptz" => {
            let at = chrono::DateTime::<chrono::Utc>::from_sql(kind, raw).ok()?;
            Value::String(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        }
        "timetz" => Value::String(zoned_time(raw)?),
        "interval" => Value::String(interval(raw)?),
        "inet" | "cidr" => Value::String(network(raw)?),
        "macaddr" | "macaddr8" => Value::String(
            raw.iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join(":"),
        ),
        "money" => Value::String(money(i64::from_be_bytes(raw.try_into().ok()?))),
        "bit" | "varbit" => Value::String(bits(raw)?),
        "jsonb" => utf8(raw.strip_prefix(&[1])?)?,
        "bytea" => Value::String(format!("<binary {} bytes>", raw.len())),
        "text" | "varchar" | "bpchar" | "name" | "char" | "citext" | "xml" | "json" | "unknown" => {
            utf8(raw)?
        }
        _ => return None,
    })
}
fn utf8(raw: &[u8]) -> Option<Value> {
    Some(Value::String(std::str::from_utf8(raw).ok()?.to_owned()))
}
fn stamp(at: chrono::NaiveDateTime) -> Value {
    Value::String(at.format("%Y-%m-%dT%H:%M:%S%.3f").to_string())
}
/// A one-dimensional array as PostgreSQL writes it: `{1,2,NULL}`.
fn list(kind: &Type, raw: &[u8]) -> Option<String> {
    let items = Vec::<Option<PgOther>>::from_sql(kind, raw).ok()?;
    let words = items.into_iter().map(|item| match item {
        None => "NULL".to_owned(),
        Some(PgOther(Value::String(text))) => quoted(text),
        Some(PgOther(value)) => value.to_string(),
    });
    Some(format!("{{{}}}", words.collect::<Vec<_>>().join(",")))
}
fn quoted(text: String) -> String {
    let plain = !text.is_empty()
        && !text.eq_ignore_ascii_case("null")
        && !text
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '{' | '}' | ',' | '"' | '\\'));
    if plain {
        return text;
    }
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
/// `HH:MM:SS`, with the microseconds when there are any.
fn clock(micros: u64) -> String {
    let (seconds, part) = (micros / 1_000_000, micros % 1_000_000);
    let whole = format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    );
    match part {
        0 => whole,
        _ => format!("{whole}.{part:06}")
            .trim_end_matches('0')
            .to_owned(),
    }
}
fn zoned_time(raw: &[u8]) -> Option<String> {
    let micros = i64::from_be_bytes(raw.get(..8)?.try_into().ok()?);
    // Seconds west of Greenwich.
    let west = i32::from_be_bytes(raw.get(8..12)?.try_into().ok()?);
    let (sign, size) = (if west > 0 { '-' } else { '+' }, west.unsigned_abs());
    let zone = format!("{sign}{:02}:{:02}", size / 3600, size / 60 % 60);
    Some(format!("{}{zone}", clock(micros.unsigned_abs())))
}
fn interval(raw: &[u8]) -> Option<String> {
    let micros = i64::from_be_bytes(raw.get(..8)?.try_into().ok()?);
    let days = i32::from_be_bytes(raw.get(8..12)?.try_into().ok()?);
    let months = i32::from_be_bytes(raw.get(12..16)?.try_into().ok()?);
    let part = |count: i32, one: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {one}s")),
    };
    let sign = if micros < 0 { "-" } else { "" };
    let time = format!("{sign}{}", clock(micros.unsigned_abs()));
    let date = [
        part(months / 12, "year"),
        part(months % 12, "mon"),
        part(days, "day"),
    ];
    let mut words: Vec<String> = date.into_iter().flatten().collect();
    if micros != 0 || words.is_empty() {
        words.push(time);
    }
    Some(words.join(" "))
}
fn network(raw: &[u8]) -> Option<String> {
    let (bits, cidr, bytes) = (*raw.get(1)?, *raw.get(2)? != 0, raw.get(4..)?);
    let (address, whole) = match bytes.len() {
        4 => {
            let four: [u8; 4] = bytes.try_into().ok()?;
            (std::net::IpAddr::from(four), 32)
        }
        _ => {
            let sixteen: [u8; 16] = bytes.try_into().ok()?;
            (std::net::IpAddr::from(sixteen), 128)
        }
    };
    Some(match cidr || bits != whole {
        true => format!("{address}/{bits}"),
        false => address.to_string(),
    })
}
fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let size = cents.unsigned_abs();
    format!("{sign}{}.{:02}", size / 100, size % 100)
}
fn bits(raw: &[u8]) -> Option<String> {
    let count = usize::try_from(i32::from_be_bytes(raw.get(..4)?.try_into().ok()?)).ok()?;
    let all: String = raw[4..].iter().map(|byte| format!("{byte:08b}")).collect();
    all.get(..count).map(str::to_owned)
}
struct PgNumeric(String);
impl<'a> FromSql<'a> for PgNumeric {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
        if raw.len() < 8 {
            return Err("The server returned an invalid numeric value.".into());
        }
        let ndigits = usize::try_from(i16::from_be_bytes([raw[0], raw[1]]))
            .map_err(|_| "The server returned an invalid numeric value.")?;
        let weight = i16::from_be_bytes([raw[2], raw[3]]);
        let sign = u16::from_be_bytes([raw[4], raw[5]]);
        let scale = usize::from(u16::from_be_bytes([raw[6], raw[7]]));
        if raw.len() != 8usize.saturating_add(ndigits.saturating_mul(2)) {
            return Err("The server returned an invalid numeric value.".into());
        }
        if sign == 0xC000 {
            return Ok(Self("NaN".into()));
        }
        let groups = raw[8..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[high, low]| u16::from_be_bytes([*high, *low]))
            .collect::<Vec<_>>();
        let mut integer = String::new();
        if weight >= 0 {
            for position in 0..=usize::from(weight as u16) {
                let digit = groups.get(position).copied().unwrap_or(0);
                if position == 0 {
                    integer.push_str(&digit.to_string());
                } else {
                    integer.push_str(&format!("{digit:04}"));
                }
            }
        }
        if integer.is_empty() {
            integer.push('0');
        }
        let mut result = integer;
        if scale > 0 {
            let mut fraction = String::new();
            for index in 1..=scale.div_ceil(4) {
                let position = i32::from(weight) + i32::try_from(index).unwrap_or(i32::MAX);
                let digit = usize::try_from(position)
                    .ok()
                    .and_then(|p| groups.get(p))
                    .copied()
                    .unwrap_or(0);
                fraction.push_str(&format!("{digit:04}"));
            }
            result.push('.');
            result.push_str(&fraction.chars().take(scale).collect::<String>());
        }
        if sign == 0x4000 && result != "0" {
            result.insert(0, '-');
        }
        Ok(Self(result))
    }
    fn accepts(ty: &Type) -> bool {
        *ty == Type::NUMERIC
    }
}
struct PgUuid(String);
impl<'a> FromSql<'a> for PgUuid {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
        if raw.len() != 16 {
            return Err("The server returned an invalid UUID value.".into());
        }
        let mut hex = String::with_capacity(36);
        for (index, byte) in raw.iter().enumerate() {
            if [4, 6, 8, 10].contains(&index) {
                hex.push('-');
            }
            hex.push_str(&format!("{byte:02x}"));
        }
        Ok(Self(hex))
    }
    fn accepts(ty: &Type) -> bool {
        *ty == Type::UUID
    }
}
pub(super) fn pg_params(values: &[Value]) -> Vec<Box<dyn ToSql + Sync>> {
    values
        .iter()
        .map(|value| match value {
            Value::Null => Box::new(Option::<String>::None) as Box<dyn ToSql + Sync>,
            Value::Bool(v) => Box::new(*v),
            Value::Number(v) => v
                .as_i64()
                .map(|n| Box::new(n) as Box<dyn ToSql + Sync>)
                .or_else(|| v.as_f64().map(|n| Box::new(n) as Box<dyn ToSql + Sync>))
                .unwrap_or_else(|| Box::new(v.to_string())),
            Value::String(v) => Box::new(v.clone()),
            other => Box::new(Json(other.clone())),
        })
        .collect()
}
fn clipped(value: Value) -> Value {
    if let Value::String(text) = value {
        let mut clipped = text.chars().take(MAX_CELL_CHARS).collect::<String>();
        if text.chars().count() > MAX_CELL_CHARS {
            clipped.push('…');
        }
        Value::String(clipped)
    } else {
        value
    }
}
fn cell_size(value: &Value) -> usize {
    value
        .as_str()
        .map_or(9, |s| s.encode_utf16().count().saturating_add(1))
}
fn millis(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}
pub(super) fn string(row: &[Value], index: usize) -> String {
    row.get(index)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| row.get(index).map(Value::to_string).unwrap_or_default())
}
pub(super) fn truth(value: Option<&Value>) -> bool {
    value.is_some_and(|v| {
        v == true
            || v == 1
            || v.as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("yes") || s == "t")
    })
}
pub(super) fn loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host == "::1"
        || host == "[::1]"
        || host.strip_prefix("127.").is_some_and(|rest| {
            rest.split('.').count() == 3 && rest.split('.').all(|p| p.parse::<u8>().is_ok())
        })
}
