//! Converts Redis protocol values into bounded grid cells.

use crate::types::{DbCell, MAX_CELL_CHARS};
use redis::Value;
use serde_json::Map;

/// Turns bytes into text or a safe binary marker.
pub fn bytes_cell(bytes: &[u8]) -> DbCell {
    match std::str::from_utf8(bytes) {
        Ok(text) => DbCell::String(text.chars().take(MAX_CELL_CHARS).collect()),
        Err(_) => DbCell::String(format!("<binary {} bytes>", bytes.len())),
    }
}

/// Marks a byte range as cut while preserving text if UTF-8 ends mid-character.
pub fn cut_cell(bytes: &[u8], full_len: u64) -> DbCell {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return DbCell::String(format!(
            "<cut text> {}",
            text.chars().take(MAX_CELL_CHARS).collect::<String>()
        ));
    }
    if let Err(error) = std::str::from_utf8(bytes) {
        let valid = error.valid_up_to();
        if error.error_len().is_none() {
            if let Ok(text) = std::str::from_utf8(&bytes[..valid]) {
                return DbCell::String(format!(
                    "<cut text> {}",
                    text.chars().take(MAX_CELL_CHARS).collect::<String>()
                ));
            }
        }
    }
    DbCell::String(format!("<binary {full_len} bytes>"))
}

/// Converts a Redis scalar into a JSON cell.
pub fn cell(value: &Value) -> DbCell {
    match value {
        Value::Nil => DbCell::Null,
        Value::Int(number) => DbCell::from(*number),
        Value::BulkString(bytes) => bytes_cell(bytes),
        Value::SimpleString(text) => bytes_cell(text.as_bytes()),
        Value::Okay => DbCell::String("OK".into()),
        Value::Double(number) => DbCell::from(*number),
        Value::Boolean(value) => DbCell::Bool(*value),
        Value::Array(values) => DbCell::Array(values.iter().map(cell).collect()),
        Value::Set(values) => DbCell::Array(values.iter().map(cell).collect()),
        Value::Map(values) => DbCell::Object(
            values
                .iter()
                .map(|(key, value)| (string(key), cell(value)))
                .collect::<Map<String, DbCell>>(),
        ),
        Value::Attribute { data, .. } => cell(data),
        Value::VerbatimString { text, .. } => bytes_cell(text.as_bytes()),
        _ => DbCell::String("[nested Redis value]".into()),
    }
}

/// Converts a RESP value to a displayable string where possible.
pub fn string(value: &Value) -> String {
    match cell(value) {
        DbCell::String(text) => text,
        DbCell::Null => String::new(),
        other => other.to_string(),
    }
}
