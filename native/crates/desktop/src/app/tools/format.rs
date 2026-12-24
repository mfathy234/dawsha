//! Validation and comparison for the JSON page, and pretty printing.

use super::{JsonToolError, JsonToolResult};

const MAX_BYTES: usize = 20 * 1024 * 1024;

/// How a parse problem reads under its editor.
pub(super) fn located(error: &dawsha_devtools::JsonError) -> String {
    format!(
        "Line {}, column {}: {}",
        error.line, error.column, error.message
    )
}

fn side(text: &str) -> Result<Option<serde_json::Value>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    if text.len() > MAX_BYTES {
        return Err("This document is larger than 20 MB, so it is not processed.".into());
    }
    dawsha_devtools::parse_json(text)
        .map(Some)
        .map_err(|error| located(&error))
}

/// Checks both documents and, when both are there and valid, compares them by path. An empty
/// `Formatted` answer means there is nothing to compare yet.
pub(super) fn compare(left: &str, right: &str) -> Result<JsonToolResult, JsonToolError> {
    match (side(left), side(right)) {
        (Err(original), Err(modified)) => Err(JsonToolError::Both(original, modified)),
        (Err(original), _) => Err(JsonToolError::Original(original)),
        (_, Err(modified)) => Err(JsonToolError::Modified(modified)),
        (Ok(Some(before)), Ok(Some(after))) => Ok(JsonToolResult::Compared(
            dawsha_devtools::diff_json(&before, &after, 5000),
        )),
        _ => Ok(JsonToolResult::Formatted(String::new())),
    }
}

/// Returns pretty JSON, or a short readable fallback if serialization fails.
pub fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "Could not format JSON.".into())
}
