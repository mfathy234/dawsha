//! JSON formatting, parse diagnostics, and path-based document differences.

use serde_json::Value;

/// A JSON syntax error with its location in the source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError {
    /// Plain sentence describing the parse problem.
    pub message: String,
    /// One-based source line.
    pub line: usize,
    /// One-based source column.
    pub column: usize,
}

/// Whether a path was added, removed, or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonChangeKind {
    /// The path exists only in the modified document.
    Added,
    /// The path exists only in the original document.
    Removed,
    /// The path exists in both documents with different values.
    Changed,
}

/// One changed JSON value and its path from the document root.
#[derive(Debug, Clone, PartialEq)]
pub struct JsonChange {
    /// Property or array path. The root is `$` when a scalar changes.
    pub path: String,
    /// Kind of change.
    pub kind: JsonChangeKind,
    /// Original value, when present.
    pub before: Option<Value>,
    /// Modified value, when present.
    pub after: Option<Value>,
}

/// Changed values and whether the requested row cap omitted more changes.
#[derive(Debug, Clone, PartialEq)]
pub struct JsonDiff {
    /// Ordered changes up to the caller's cap.
    pub changes: Vec<JsonChange>,
    /// Whether at least one more change existed.
    pub truncated: bool,
}

/// Formats valid JSON with two spaces per indent level.
pub fn format_json(text: &str) -> Result<String, JsonError> {
    let value = parse_json(text)?;
    serde_json::to_string_pretty(&value).map_err(|_| JsonError {
        message: "The JSON value could not be formatted.".into(),
        line: 1,
        column: 1,
    })
}

/// Removes insignificant whitespace from valid JSON.
pub fn minify_json(text: &str) -> Result<String, JsonError> {
    let value = parse_json(text)?;
    serde_json::to_string(&value).map_err(|_| JsonError {
        message: "The JSON value could not be minified.".into(),
        line: 1,
        column: 1,
    })
}

fn parse_json(text: &str) -> Result<Value, JsonError> {
    if text.trim().is_empty() {
        return Err(JsonError {
            message: "There is no JSON here yet.".into(),
            line: 1,
            column: 1,
        });
    }
    serde_json::from_str(text).map_err(|error| {
        crate::json_locate::locate(text).unwrap_or(JsonError {
            message: error.to_string(),
            line: error.line().max(1),
            column: error.column().max(1),
        })
    })
}

/// Parses a document, with the released app's message and position for the first syntax error.
pub fn parse(text: &str) -> Result<Value, JsonError> {
    parse_json(text)
}

/// Compares values by object property and array index, stopping after `limit` rows.
pub fn diff_json(before: &Value, after: &Value, limit: usize) -> JsonDiff {
    let mut diff = JsonDiff {
        changes: Vec::new(),
        truncated: false,
    };
    walk(before, after, "$", limit, &mut diff);
    diff
}

fn walk(before: &Value, after: &Value, path: &str, limit: usize, diff: &mut JsonDiff) {
    if diff.truncated || before == after {
        return;
    }
    match (before, after) {
        (Value::Object(left), Value::Object(right)) => {
            for key in left
                .keys()
                .chain(right.keys().filter(|key| !left.contains_key(*key)))
            {
                if left.contains_key(key) && right.contains_key(key) {
                    let child = child_path(path, key);
                    if let (Some(a), Some(b)) = (left.get(key), right.get(key)) {
                        walk(a, b, &child, limit, diff);
                    }
                } else if let Some(value) = right.get(key) {
                    push_change(
                        diff,
                        limit,
                        JsonChange {
                            path: child_path(path, key),
                            kind: JsonChangeKind::Added,
                            before: None,
                            after: Some(value.clone()),
                        },
                    );
                } else if let Some(value) = left.get(key) {
                    push_change(
                        diff,
                        limit,
                        JsonChange {
                            path: child_path(path, key),
                            kind: JsonChangeKind::Removed,
                            before: Some(value.clone()),
                            after: None,
                        },
                    );
                }
                if diff.truncated {
                    return;
                }
            }
        }
        (Value::Array(left), Value::Array(right)) => {
            for index in 0..left.len().max(right.len()) {
                let child = format!("{}[{index}]", if path == "$" { "" } else { path });
                match (left.get(index), right.get(index)) {
                    (Some(a), Some(b)) => walk(a, b, &child, limit, diff),
                    (None, Some(value)) => push_change(
                        diff,
                        limit,
                        JsonChange {
                            path: child,
                            kind: JsonChangeKind::Added,
                            before: None,
                            after: Some(value.clone()),
                        },
                    ),
                    (Some(value), None) => push_change(
                        diff,
                        limit,
                        JsonChange {
                            path: child,
                            kind: JsonChangeKind::Removed,
                            before: Some(value.clone()),
                            after: None,
                        },
                    ),
                    (None, None) => {}
                }
                if diff.truncated {
                    return;
                }
            }
        }
        _ => push_change(
            diff,
            limit,
            JsonChange {
                path: if path == "$" { "$".into() } else { path.into() },
                kind: JsonChangeKind::Changed,
                before: Some(before.clone()),
                after: Some(after.clone()),
            },
        ),
    }
}

fn push_change(diff: &mut JsonDiff, limit: usize, change: JsonChange) {
    if diff.changes.len() < limit {
        diff.changes.push(change);
    } else {
        diff.truncated = true;
    }
}

fn child_path(parent: &str, key: &str) -> String {
    let mut characters = key.chars();
    let identifier = characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || matches!(first, '_' | '$'))
        && characters
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '$'));
    if identifier {
        format!(
            "{}{}{}",
            if parent == "$" { "" } else { parent },
            if parent == "$" { "" } else { "." },
            key
        )
    } else {
        let mut escaped = String::from("\"");
        for character in key.chars() {
            match character {
                '"' => escaped.push_str("\\\""),
                '\\' => escaped.push_str("\\\\"),
                '\u{08}' => escaped.push_str("\\b"),
                '\u{0c}' => escaped.push_str("\\f"),
                '\n' => escaped.push_str("\\n"),
                '\r' => escaped.push_str("\\r"),
                '\t' => escaped.push_str("\\t"),
                control if control.is_control() => {
                    escaped.push_str(&format!("\\u{:04x}", u32::from(control)));
                }
                visible => escaped.push(visible),
            }
        }
        escaped.push('"');
        format!("{}[{escaped}]", if parent == "$" { "" } else { parent })
    }
}
