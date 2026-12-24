//! SQL Server parameter handling and result value conversion.
use crate::types::DbCell;
use serde_json::Value;
use tiberius::Row;

pub(super) fn loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host == "::1" || host.starts_with("127.")
}

pub(super) fn param_to_string(value: &Value) -> Option<String> {
    if value.is_null() {
        None
    } else if let Some(text) = value.as_str() {
        Some(text.into())
    } else {
        Some(value.to_string())
    }
}

pub(super) fn json_text(row: &[Value], index: usize) -> String {
    row.get(index)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_default()
}

pub(super) fn json_value(row: &[Value], index: usize) -> Value {
    row.get(index).cloned().unwrap_or(Value::Null)
}

pub(super) fn tds_value(row: &Row, index: usize) -> Value {
    if let Some(v) = row.try_get::<bool, _>(index).ok().flatten() {
        return Value::Bool(v);
    }
    if let Some(v) = row.try_get::<i32, _>(index).ok().flatten() {
        return Value::from(v);
    }
    if let Some(v) = row.try_get::<i64, _>(index).ok().flatten() {
        return Value::from(v);
    }
    if let Some(v) = row.try_get::<f64, _>(index).ok().flatten() {
        return serde_json::Number::from_f64(v)
            .map(Value::Number)
            .unwrap_or(Value::Null);
    }
    row.try_get::<&str, _>(index)
        .ok()
        .flatten()
        .map(|v| Value::String(v.into()))
        .unwrap_or(Value::Null)
}

pub(super) fn row_values(row: &Row) -> Vec<DbCell> {
    (0..row.columns().len())
        .map(|index| tds_value(row, index))
        .collect()
}
