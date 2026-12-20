//! Reads single JSON values from agent records, treating anything missing or malformed as absent.
use serde_json::{Map, Value};

/// A token count: a finite positive number, otherwise zero.
pub fn count(value: Option<&Value>) -> f64 {
    value
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite() && *number > 0.0)
        .unwrap_or(0.0)
}

/// Text that is not blank, as it was written.
pub fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|item| !item.trim().is_empty())
        .map(str::to_string)
}

/// A JSON object, when the value is one.
pub fn object(value: Option<&Value>) -> Option<&Map<String, Value>> {
    value.and_then(Value::as_object)
}

/// A record that is a JSON object, or None for a broken or non-object line.
pub fn record(line: &str) -> Option<Value> {
    serde_json::from_str::<Value>(line)
        .ok()
        .filter(Value::is_object)
}

/// The text of a field of a record, when it is a string equal to `wanted`.
pub fn is_type(record: &Value, wanted: &str) -> bool {
    record.get("type").and_then(Value::as_str) == Some(wanted)
}
