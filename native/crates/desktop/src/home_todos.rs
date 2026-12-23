//! The person's own to-dos on Home and the notes they keep for each day, saved with Electron's names. Pure.

use serde_json::{json, Value};
use std::collections::BTreeMap;

const MAX_TODOS: usize = 300;
const MAX_TEXT: usize = 300;
/// The longest note one day keeps, and how many days are kept.
pub const NOTE_MAX: usize = 4000;
const NOTE_DAYS: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeTodo {
    pub id: String,
    pub text: String,
    pub done: bool,
    /// The folder it belongs to, or None for a general one.
    pub project: Option<String>,
    pub created_at: i64,
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

pub fn parse(value: &Value) -> Vec<HomeTodo> {
    let mut todos: Vec<HomeTodo> = Vec::new();
    for item in value.as_array().into_iter().flatten() {
        let text = |key: &str| item.get(key).and_then(Value::as_str);
        let id = cut(text("id").unwrap_or_default(), 64);
        let words = cut(text("text").unwrap_or_default().trim(), MAX_TEXT);
        if id.is_empty() || words.is_empty() || todos.iter().any(|seen| seen.id == id) {
            continue;
        }
        todos.push(HomeTodo {
            id,
            text: words,
            done: item.get("done").and_then(Value::as_bool) == Some(true),
            project: text("projectId").map(str::to_string),
            created_at: item
                .get("createdAt")
                .and_then(Value::as_i64)
                .unwrap_or_default(),
        });
        if todos.len() >= MAX_TODOS {
            break;
        }
    }
    todos
}

pub fn to_value(todos: &[HomeTodo]) -> Value {
    Value::Array(
        todos
            .iter()
            .map(|todo| {
                json!({
                    "id": todo.id,
                    "text": todo.text,
                    "done": todo.done,
                    "projectId": todo.project,
                    "createdAt": todo.created_at,
                })
            })
            .collect(),
    )
}

pub fn parse_notes(value: &Value) -> BTreeMap<String, String> {
    value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(day, note)| Some((day.clone(), cut(note.as_str()?, NOTE_MAX))))
        .collect()
}

/// The list with `text` added at the top; blank text adds nothing.
pub fn added(todos: &[HomeTodo], text: &str, project: Option<String>, now: i64) -> Vec<HomeTodo> {
    let words = cut(text.trim(), MAX_TEXT);
    if words.is_empty() {
        return todos.to_vec();
    }
    let mut number = todos.len();
    let mut id = format!("todo-{now:x}-{number}");
    while todos.iter().any(|todo| todo.id == id) {
        number += 1;
        id = format!("todo-{now:x}-{number}");
    }
    std::iter::once(HomeTodo {
        id,
        text: words,
        done: false,
        project,
        created_at: now,
    })
    .chain(todos.iter().cloned())
    .take(MAX_TODOS)
    .collect()
}

pub fn toggled(todos: &[HomeTodo], id: &str) -> Vec<HomeTodo> {
    todos
        .iter()
        .map(|todo| HomeTodo {
            done: todo.done != (todo.id == id),
            ..todo.clone()
        })
        .collect()
}

pub fn removed(todos: &[HomeTodo], id: &str) -> Vec<HomeTodo> {
    todos.iter().filter(|todo| todo.id != id).cloned().collect()
}

pub fn without_done(todos: &[HomeTodo]) -> Vec<HomeTodo> {
    todos.iter().filter(|todo| !todo.done).cloned().collect()
}

/// The notes with `day` set to `text`; an empty note is dropped, and only the newest days are kept.
pub fn noted(notes: &BTreeMap<String, String>, day: &str, text: &str) -> BTreeMap<String, String> {
    let mut next = notes.clone();
    if text.trim().is_empty() {
        next.remove(day);
    } else {
        next.insert(day.to_string(), cut(text, NOTE_MAX));
    }
    while next.len() > NOTE_DAYS {
        next.pop_first();
    }
    next
}
