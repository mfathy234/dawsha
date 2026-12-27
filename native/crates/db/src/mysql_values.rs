//! MySQL value conversion and driver helpers.
use crate::types::MAX_CELL_CHARS;
use mysql::{consts::ColumnType, Column, Value as MysqlValue};
use serde_json::Value;
use std::time::Instant;
/// The character set number of columns that hold bytes. Numbers, dates and JSON carry it too.
const BYTES: u16 = 63;

/// How the bytes the server sends for a column are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Text,
    Number,
    Binary,
}

impl Shape {
    pub(super) fn of(column: &Column) -> Self {
        use ColumnType as T;
        match column.column_type() {
            T::MYSQL_TYPE_TINY
            | T::MYSQL_TYPE_SHORT
            | T::MYSQL_TYPE_INT24
            | T::MYSQL_TYPE_LONG
            | T::MYSQL_TYPE_LONGLONG
            | T::MYSQL_TYPE_YEAR
            | T::MYSQL_TYPE_FLOAT
            | T::MYSQL_TYPE_DOUBLE => Self::Number,
            T::MYSQL_TYPE_BIT | T::MYSQL_TYPE_GEOMETRY => Self::Binary,
            T::MYSQL_TYPE_STRING
            | T::MYSQL_TYPE_VAR_STRING
            | T::MYSQL_TYPE_VARCHAR
            | T::MYSQL_TYPE_TINY_BLOB
            | T::MYSQL_TYPE_MEDIUM_BLOB
            | T::MYSQL_TYPE_LONG_BLOB
            | T::MYSQL_TYPE_BLOB
                if column.character_set() == BYTES =>
            {
                Self::Binary
            }
            _ => Self::Text,
        }
    }
}

/// The number the text says, exactly as the server wrote it; other text stays text.
fn number(text: String) -> Value {
    match serde_json::from_str::<Value>(&text) {
        Ok(value) if value.is_number() => value,
        _ => Value::String(text),
    }
}

pub(super) fn mysql_value(value: MysqlValue, shape: Shape) -> Value {
    match value {
        MysqlValue::NULL => Value::Null,
        MysqlValue::Int(v) => Value::from(v),
        MysqlValue::UInt(v) => Value::from(v),
        MysqlValue::Float(v) => serde_json::Number::from_f64(f64::from(v))
            .map(Value::Number)
            .unwrap_or(Value::Null),
        MysqlValue::Double(v) => serde_json::Number::from_f64(v)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        MysqlValue::Bytes(v) if shape == Shape::Number => {
            number(String::from_utf8_lossy(&v).into_owned())
        }
        MysqlValue::Bytes(v) if shape == Shape::Binary => {
            Value::String(format!("<binary {} bytes>", v.len()))
        }
        MysqlValue::Bytes(v) => clipped(Value::String(String::from_utf8_lossy(&v).into_owned())),
        MysqlValue::Date(y, m, d, h, mi, s, us) => Value::String(format!(
            "{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}.{us:06}"
        )),
        MysqlValue::Time(neg, days, h, m, s, us) => Value::String(format!(
            "{}{} {h:02}:{m:02}:{s:02}.{us:06}",
            if neg { "-" } else { "" },
            days
        )),
    }
}
pub(super) fn mysql_optional_value(value: Option<MysqlValue>, shape: Shape) -> Value {
    value
        .map(|item| mysql_value(item, shape))
        .unwrap_or(Value::Null)
}
pub(super) fn clipped(value: Value) -> Value {
    match value {
        Value::String(text) if text.chars().count() > MAX_CELL_CHARS => {
            let mut clipped = text.chars().take(MAX_CELL_CHARS).collect::<String>();
            clipped.push('…');
            Value::String(clipped)
        }
        other => other,
    }
}
pub(super) fn cell_size(value: &Value) -> usize {
    value
        .as_str()
        .map_or(9, |s| s.encode_utf16().count().saturating_add(1))
}
pub(super) fn millis(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}
pub(super) fn string(row: &[Value], index: usize) -> String {
    row.get(index)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| row.get(index).map(Value::to_string).unwrap_or_default())
}
pub(super) fn loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host == "::1"
        || host == "[::1]"
        || host.strip_prefix("127.").is_some_and(|rest| {
            rest.split('.').count() == 3 && rest.split('.').all(|p| p.parse::<u8>().is_ok())
        })
}
