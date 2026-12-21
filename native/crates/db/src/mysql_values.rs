//! MySQL value conversion and driver helpers.
use crate::types::MAX_CELL_CHARS;
use mysql::Value as MysqlValue;
use serde_json::Value;
use std::time::Instant;
pub(super) fn mysql_value(value: MysqlValue, binary: bool) -> Value {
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
        MysqlValue::Bytes(v) if binary => Value::String(format!("<binary {} bytes>", v.len())),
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
pub(super) fn mysql_optional_value(value: Option<MysqlValue>, binary: bool) -> Value {
    value
        .map(|item| mysql_value(item, binary))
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
