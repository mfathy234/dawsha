//! Turns language server answers into what code navigation shows: locations, hover text, rename edits and call hierarchy.

use crate::text::file_path_from_uri;
use crate::types::Position;
use serde_json::{json, Value};

/// A place a server named: a file and a one-based line and column. `outside` marks a URI that is not a local file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerLocation {
    pub file: String,
    pub line: u64,
    pub column: u64,
    pub outside: bool,
}

/// The hover text of a symbol: its declaration line and its documentation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerHover {
    pub display: String,
    pub documentation: String,
}

/// One text edit with one-based, exclusive-end positions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub line: u64,
    pub column: u64,
    pub end_line: u64,
    pub end_column: u64,
    pub new_text: String,
}

/// The edits a rename makes to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerFileEdits {
    pub file: String,
    pub edits: Vec<TextEdit>,
}

/// A caller or callee of a symbol, with the sites of the calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerCall {
    pub name: String,
    pub symbol: ServerLocation,
    pub calls: Vec<ServerLocation>,
}

/// Which way the call hierarchy is walked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallDirection {
    Incoming,
    Outgoing,
}

impl CallDirection {
    fn method(self) -> &'static str {
        match self {
            CallDirection::Incoming => "callHierarchy/incomingCalls",
            CallDirection::Outgoing => "callHierarchy/outgoingCalls",
        }
    }
}

fn one_based(value: usize) -> u64 {
    u64::try_from(value.saturating_add(1)).unwrap_or(u64::MAX)
}

fn location(uri: &str, position: Position) -> ServerLocation {
    let (line, column) = (one_based(position.line), one_based(position.character));
    match file_path_from_uri(uri) {
        Some(file) => ServerLocation {
            file,
            line,
            column,
            outside: false,
        },
        None => ServerLocation {
            file: uri.to_string(),
            line,
            column,
            outside: true,
        },
    }
}

fn items(raw: &Value) -> Vec<&Value> {
    match raw {
        Value::Array(values) => values.iter().collect(),
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

/// The places a definition, implementation or reference answer names. Both LocationLink and Location shapes are read.
pub fn locations(raw: &Value) -> Vec<ServerLocation> {
    items(raw)
        .into_iter()
        .filter_map(|value| {
            let uri = value
                .get("uri")
                .or_else(|| value.get("targetUri"))
                .and_then(Value::as_str)?;
            let start = value
                .get("range")
                .or_else(|| value.get("targetSelectionRange"))
                .or_else(|| value.get("targetRange"))
                .and_then(|range| range.get("start"))?;
            Some(location(uri, Position::from_json(start)?))
        })
        .collect()
}

const FENCE: &str = "```";

/// Splits one markup block: a fenced code block gives the display line, and the text after it the documentation.
fn markup(value: &str) -> ServerHover {
    let trimmed = value.trim_start();
    if let Some(rest) = trimmed.strip_prefix(FENCE) {
        if let Some(newline) = rest.find('\n') {
            let body_all = &rest[newline + 1..];
            if let Some(close) = body_all.find(FENCE) {
                let body = body_all[..close]
                    .strip_suffix('\n')
                    .unwrap_or(&body_all[..close]);
                return ServerHover {
                    display: body.trim().to_string(),
                    documentation: body_all[close + FENCE.len()..].trim().to_string(),
                };
            }
        }
    }
    ServerHover {
        display: String::new(),
        documentation: value.trim().to_string(),
    }
}

/// The hover text of a hover answer. Plain text, markup, and arrays of either are all accepted.
pub fn hover(raw: &Value) -> ServerHover {
    let Some(contents) = raw.get("contents") else {
        return ServerHover::default();
    };
    if contents.get("kind").is_some() {
        return markup(
            contents
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        );
    }
    let mut display = Vec::new();
    let mut documentation = Vec::new();
    for value in items(contents) {
        match value {
            Value::String(text) => documentation.push(text.clone()),
            other if other.get("language").is_some() => display.push(
                other
                    .get("value")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            ),
            other => documentation.push(
                other
                    .get("value")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            ),
        }
    }
    ServerHover {
        display: display.join("\n"),
        documentation: documentation.join("\n"),
    }
}

fn edit_of(edit: &Value) -> Result<TextEdit, String> {
    let start = edit
        .pointer("/range/start")
        .and_then(Position::from_json)
        .ok_or_else(rename_error)?;
    let end = edit
        .pointer("/range/end")
        .and_then(Position::from_json)
        .ok_or_else(rename_error)?;
    let new_text = edit
        .get("newText")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    Ok(TextEdit {
        line: one_based(start.line),
        column: one_based(start.character),
        end_line: one_based(end.line),
        end_column: one_based(end.character),
        new_text,
    })
}

fn rename_error() -> String {
    "Rename requires file operations that this editor cannot safely apply.".to_string()
}

fn push_edits(
    out: &mut Vec<ServerFileEdits>,
    uri: &str,
    edits: Vec<TextEdit>,
) -> Result<(), String> {
    let file = file_path_from_uri(uri)
        .ok_or_else(|| "The language server returned a file that is not on disk.".to_string())?;
    match out.iter_mut().find(|entry| entry.file == file) {
        Some(entry) => entry.edits.extend(edits),
        None => out.push(ServerFileEdits { file, edits }),
    }
    Ok(())
}

/// The edits of a rename answer, grouped by file. A document change that adds, moves or deletes files is refused.
pub fn rename(raw: &Value) -> Result<Vec<ServerFileEdits>, String> {
    if !raw.is_object() {
        return Err("The language server did not return rename edits.".to_string());
    }
    let mut out = Vec::new();
    if let Some(changes) = raw.get("changes").and_then(Value::as_object) {
        for (uri, edits) in changes {
            let list = edits
                .as_array()
                .ok_or_else(rename_error)?
                .iter()
                .map(edit_of)
                .collect::<Result<Vec<_>, _>>()?;
            push_edits(&mut out, uri, list)?;
        }
    }
    if let Some(documents) = raw.get("documentChanges").and_then(Value::as_array) {
        for change in documents {
            let uri = change
                .pointer("/textDocument/uri")
                .and_then(Value::as_str)
                .ok_or_else(rename_error)?;
            let edits = change
                .get("edits")
                .and_then(Value::as_array)
                .ok_or_else(rename_error)?;
            let list = edits.iter().map(edit_of).collect::<Result<Vec<_>, _>>()?;
            push_edits(&mut out, uri, list)?;
        }
    }
    Ok(out)
}

/// The callers or callees of the symbol at a position: prepare the item, then ask for its calls, for at most 100 items.
pub fn calls<F>(
    mut ask: F,
    params: Value,
    direction: CallDirection,
) -> Result<Vec<ServerCall>, String>
where
    F: FnMut(&str, Value) -> Result<Value, String>,
{
    let prepared = ask("textDocument/prepareCallHierarchy", params)?;
    let mut out = Vec::new();
    for item in items(&prepared).into_iter().take(100) {
        let answer = ask(direction.method(), json!({ "item": item }))?;
        let item_uri = item.get("uri").and_then(Value::as_str).unwrap_or_default();
        for call in items(&answer) {
            let Some(target) = call.get("from").or_else(|| call.get("to")) else {
                continue;
            };
            let (Some(target_uri), Some(start)) = (
                target.get("uri").and_then(Value::as_str),
                target
                    .pointer("/selectionRange/start")
                    .and_then(Position::from_json),
            ) else {
                continue;
            };
            let site_uri = if direction == CallDirection::Incoming {
                target_uri
            } else {
                item_uri
            };
            let sites = call
                .get("fromRanges")
                .and_then(Value::as_array)
                .map(|ranges| {
                    ranges
                        .iter()
                        .filter_map(|range| {
                            Position::from_json(range.get("start")?)
                                .map(|position| location(site_uri, position))
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.push(ServerCall {
                name: target
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                symbol: location(target_uri, start),
                calls: sites,
            });
        }
    }
    Ok(out)
}
