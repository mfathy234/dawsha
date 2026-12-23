//! Reads completion, signature and code action answers, and turns server ranges into editor changes.

use dawsha_editor::{Buffer, Change, Position};
use serde_json::{json, Value};

/// A server range: zero-based lines and UTF-16 columns.
pub type Range16 = ((usize, usize), (usize, usize));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextChange {
    pub range: Range16,
    pub text: String,
}

/// One row of the completion list.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub label: String,
    pub detail: String,
    pub kind: &'static str,
    pub insert: String,
    pub snippet: bool,
    pub range: Option<Range16>,
    pub filter: String,
    pub sort: String,
    pub additional: Vec<TextChange>,
    pub raw: Value,
}

/// The signature shown above the caret, with the byte range of the parameter being written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub label: String,
    pub parameter: Option<(usize, usize)>,
    pub documentation: String,
}

/// One quick fix.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub title: String,
    pub preferred: bool,
    pub raw: Value,
}

fn point(value: &Value) -> Option<(usize, usize)> {
    Some((
        usize::try_from(value.get("line")?.as_u64()?).ok()?,
        usize::try_from(value.get("character")?.as_u64()?).ok()?,
    ))
}

pub fn range(value: &Value) -> Option<Range16> {
    Some((point(value.get("start")?)?, point(value.get("end")?)?))
}

pub fn text_change(value: &Value) -> Option<TextChange> {
    Some(TextChange {
        range: range(value.get("range").or_else(|| value.get("insert"))?)?,
        text: value.get("newText")?.as_str()?.to_string(),
    })
}

pub fn text_changes(value: Option<&Value>) -> Vec<TextChange> {
    value
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(text_change).collect())
        .unwrap_or_default()
}

fn kind_name(kind: u64) -> &'static str {
    match kind {
        2 => "method",
        3 => "function",
        4 => "constructor",
        5 => "field",
        6 => "variable",
        7 => "class",
        8 => "interface",
        9 => "module",
        10 => "property",
        13 => "enum",
        14 => "keyword",
        15 => "snippet",
        17 => "file",
        19 => "folder",
        20 => "member",
        21 => "constant",
        22 => "struct",
        _ => "",
    }
}

/// The items of a completion answer, in the server's order of preference, and whether more typing needs a new request.
pub fn completion(raw: &Value) -> (Vec<Item>, bool) {
    let list = raw.as_array().or_else(|| raw.get("items")?.as_array());
    let defaults = raw
        .pointer("/itemDefaults/editRange")
        .and_then(|value| range(value).or_else(|| range(value.get("insert")?)));
    let mut items: Vec<Item> = list
        .into_iter()
        .flatten()
        .filter_map(|value| {
            let label = value.get("label")?.as_str()?.to_string();
            let edit = value.get("textEdit").and_then(text_change);
            let text = |key: &str| value.get(key).and_then(Value::as_str);
            let insert = edit
                .as_ref()
                .map(|edit| edit.text.clone())
                .or_else(|| text("textEditText").map(str::to_string))
                .or_else(|| text("insertText").map(str::to_string))
                .unwrap_or_else(|| label.clone());
            Some(Item {
                detail: text("detail")
                    .or_else(|| value.pointer("/labelDetails/description")?.as_str())
                    .unwrap_or_default()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_string(),
                kind: kind_name(value.get("kind").and_then(Value::as_u64).unwrap_or(0)),
                snippet: value.get("insertTextFormat").and_then(Value::as_u64) == Some(2),
                range: edit.map(|edit| edit.range).or(defaults),
                filter: text("filterText").unwrap_or(&label).to_lowercase(),
                sort: text("sortText").unwrap_or(&label).to_string(),
                additional: text_changes(value.get("additionalTextEdits")),
                raw: value.clone(),
                insert,
                label,
            })
        })
        .collect();
    items.sort_by(|a, b| a.sort.cmp(&b.sort));
    let incomplete = raw.get("isIncomplete").and_then(Value::as_bool) == Some(true);
    (items, incomplete)
}

fn matches(haystack: &str, word: &str) -> bool {
    let mut rest = haystack.chars();
    word.chars().all(|wanted| rest.any(|found| found == wanted))
}

/// The items the typed word keeps: those starting with it first, then those holding its letters in order.
pub fn filtered(items: &[Item], word: &str) -> Vec<usize> {
    let word = word.to_lowercase();
    let mut kept: Vec<usize> = (0..items.len())
        .filter(|&at| matches(&items[at].filter, &word))
        .collect();
    kept.sort_by_key(|&at| !items[at].filter.starts_with(&word));
    kept
}

/// A snippet as plain text, with the character offset of its first stop.
pub fn plain_snippet(snippet: &str) -> (String, Option<usize>) {
    let mut out = String::new();
    let mut stop: Option<(u32, usize)> = None;
    let mut depth = 0usize;
    let mut chars = snippet.chars().peekable();
    let number = |chars: &mut std::iter::Peekable<std::str::Chars<'_>>| {
        let mut value = None;
        while let Some(digit) = chars.peek().and_then(|c| c.to_digit(10)) {
            value = Some(
                value
                    .unwrap_or(0u32)
                    .saturating_mul(10)
                    .saturating_add(digit),
            );
            chars.next();
        }
        value
    };
    let mut mark = |index: u32, at: usize| {
        let order = if index == 0 { u32::MAX } else { index };
        if stop.is_none_or(|(held, _)| order < held) {
            stop = Some((order, at));
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '$' if chars.peek().is_some_and(char::is_ascii_digit) => {
                if let Some(index) = number(&mut chars) {
                    mark(index, out.chars().count());
                }
            }
            '$' if chars.peek() == Some(&'{') => {
                chars.next();
                match number(&mut chars) {
                    Some(index) => mark(index, out.chars().count()),
                    None => {
                        while chars.peek().is_some_and(|c| *c != ':' && *c != '}') {
                            chars.next();
                        }
                    }
                }
                match chars.next() {
                    Some(':') => depth += 1,
                    Some('|') => {
                        while let Some(next) = chars.peek().copied() {
                            if next == ',' || next == '|' {
                                break;
                            }
                            out.push(next);
                            chars.next();
                        }
                        for next in chars.by_ref() {
                            if next == '}' {
                                break;
                            }
                        }
                    }
                    _ => {}
                }
            }
            '}' if depth > 0 => depth -= 1,
            _ => out.push(c),
        }
    }
    (out, stop.map(|(_, at)| at))
}

fn offset(buffer: &Buffer, (line, column): (usize, usize)) -> usize {
    let line = line.min(buffer.line_count().saturating_sub(1));
    buffer.offset_of(Position {
        line,
        column: buffer.column_from_utf16(line, column),
    })
}

/// Server changes as editor changes, sorted; `None` when two of them overlap.
pub fn changes(buffer: &Buffer, edits: &[TextChange]) -> Option<Vec<Change>> {
    let mut list: Vec<Change> = edits
        .iter()
        .map(|edit| Change {
            start: offset(buffer, edit.range.0),
            end: offset(buffer, edit.range.1),
            text: edit.text.clone(),
        })
        .collect();
    list.sort_by_key(|change| (change.start, change.end));
    list.windows(2)
        .all(|pair| pair[0].end <= pair[1].start)
        .then_some(list)
}

/// The LSP position of a character offset.
pub fn position(buffer: &Buffer, at: usize) -> Value {
    let position = buffer.position_of(at);
    json!({ "line": position.line, "character": buffer.utf16_column(position) })
}

pub fn signature(raw: &Value) -> Option<Signature> {
    let list = raw.get("signatures")?.as_array()?;
    let active = raw
        .get("activeSignature")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let chosen = list
        .get(usize::try_from(active).ok()?)
        .or_else(|| list.first())?;
    let label = chosen.get("label")?.as_str()?.to_string();
    let index = chosen
        .get("activeParameter")
        .or_else(|| raw.get("activeParameter"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let parameter = chosen
        .get("parameters")
        .and_then(Value::as_array)
        .and_then(|list| list.get(usize::try_from(index).ok()?))
        .and_then(|found| {
            let held = found.get("label")?;
            if let Some(name) = held.as_str() {
                return label.find(name).map(|at| (at, at + name.len()));
            }
            let unit = |at: usize| usize::try_from(held.get(at)?.as_u64()?).ok();
            let byte = |units: usize| {
                let mut seen = 0;
                label
                    .char_indices()
                    .find(|(_, c)| {
                        let found = seen >= units;
                        seen += c.len_utf16();
                        found
                    })
                    .map_or(label.len(), |(at, _)| at)
            };
            Some((byte(unit(0)?), byte(unit(1)?)))
        });
    let documentation = chosen.get("documentation");
    Some(Signature {
        documentation: documentation
            .and_then(|value| value.as_str().or_else(|| value.get("value")?.as_str()))
            .unwrap_or_default()
            .lines()
            .take(4)
            .collect::<Vec<_>>()
            .join("\n"),
        parameter,
        label,
    })
}

pub fn actions(raw: &Value) -> Vec<Action> {
    let mut list: Vec<Action> = raw
        .as_array()
        .into_iter()
        .flatten()
        .filter(|value| value.get("disabled").is_none())
        .filter_map(|value| {
            Some(Action {
                title: value.get("title")?.as_str()?.to_string(),
                preferred: value.get("isPreferred").and_then(Value::as_bool) == Some(true),
                raw: value.clone(),
            })
        })
        .collect();
    list.sort_by_key(|action| !action.preferred);
    list
}
