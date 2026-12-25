//! The person's one list of tasks and notes (Home's to-dos, the Notes page and `dawsha-notes`) and the note of each day,
//! saved with Dawsha 1's names. What an item gained since is optional, so an older version still reads it. Pure.

use crate::notebook::{self, Linked, BODY_MAX, NOTES_MAX, TASKS_MAX};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MAX_ITEMS: usize = TASKS_MAX + NOTES_MAX;
const MAX_TEXT: usize = notebook::TITLE_MAX;
/// The longest note one day keeps, and how many days are kept.
pub const NOTE_MAX: usize = 4000;
const NOTE_DAYS: usize = 60;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HomeTodo {
    pub id: String,
    pub text: String,
    pub done: bool,
    /// The folder it belongs to, or None for a general one.
    pub project: Option<String>,
    pub created_at: i64,
    /// A note rather than a task; `text` is its title.
    pub note: bool,
    pub body: String,
    pub links: Vec<Linked>,
    pub changed_at: i64,
    /// The agent that added it; None for the person.
    pub author: Option<String>,
    /// Whether no agent may read it.
    pub hidden: bool,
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
        let note = text("kind") == Some("note");
        let held = todos.iter().filter(|seen| seen.note == note).count();
        if held >= if note { NOTES_MAX } else { TASKS_MAX } {
            continue;
        }
        let created_at = item
            .get("createdAt")
            .and_then(Value::as_i64)
            .unwrap_or_default();
        todos.push(HomeTodo {
            id,
            text: words,
            done: !note && item.get("done").and_then(Value::as_bool) == Some(true),
            project: text("projectId").map(str::to_string),
            created_at,
            note,
            body: cut(text("body").unwrap_or_default(), BODY_MAX),
            links: notebook::parse_links(item.get("links")),
            changed_at: item
                .get("changedAt")
                .and_then(Value::as_i64)
                .unwrap_or(created_at),
            author: text("author").map(|name| cut(name, 40)),
            // Anything but a plain "false" in a damaged entry reads as hidden.
            hidden: item
                .get("hidden")
                .is_some_and(|hidden| hidden != &Value::Bool(false)),
        });
        if todos.len() >= MAX_ITEMS {
            break;
        }
    }
    todos
}

fn saved(todo: &HomeTodo) -> Value {
    let mut item = json!({
        "id": todo.id,
        "text": todo.text,
        "done": todo.done,
        "projectId": todo.project,
        "createdAt": todo.created_at,
    });
    if todo.note {
        item["kind"] = "note".into();
    }
    if !todo.body.is_empty() {
        item["body"] = todo.body.clone().into();
    }
    if !todo.links.is_empty() {
        item["links"] = notebook::links_value(&todo.links);
    }
    if todo.changed_at != todo.created_at {
        item["changedAt"] = todo.changed_at.into();
    }
    if let Some(author) = &todo.author {
        item["author"] = author.clone().into();
    }
    if todo.hidden {
        item["hidden"] = true.into();
    }
    item
}

pub fn to_value(todos: &[HomeTodo]) -> Value {
    Value::Array(todos.iter().map(saved).collect())
}

pub fn parse_notes(value: &Value) -> BTreeMap<String, String> {
    value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(day, note)| Some((day.clone(), cut(note.as_str()?, NOTE_MAX))))
        .collect()
}

/// An id no item of the list holds. It says nothing of how many there are, since agents see it.
pub fn fresh_id(todos: &[HomeTodo], now: i64) -> String {
    let mut number = 0;
    let mut id = format!("todo-{now:x}-{number}");
    while todos.iter().any(|todo| todo.id == id) {
        number += 1;
        id = format!("todo-{now:x}-{number}");
    }
    id
}

/// The list with `item` added at the top; a blank title or a full list adds nothing.
pub fn put(todos: &[HomeTodo], item: HomeTodo) -> Vec<HomeTodo> {
    let words = cut(item.text.trim(), MAX_TEXT);
    let max = if item.note { NOTES_MAX } else { TASKS_MAX };
    let held = todos.iter().filter(|todo| todo.note == item.note).count();
    if words.is_empty() || held >= max {
        return todos.to_vec();
    }
    std::iter::once(HomeTodo {
        id: fresh_id(todos, item.created_at),
        text: words,
        body: cut(&item.body, BODY_MAX),
        changed_at: item.created_at,
        ..item
    })
    .chain(todos.iter().cloned())
    .collect()
}

/// The list with the task `text` added at the top; blank text adds nothing.
pub fn added(todos: &[HomeTodo], text: &str, project: Option<String>, now: i64) -> Vec<HomeTodo> {
    put(
        todos,
        HomeTodo {
            text: text.to_string(),
            project,
            created_at: now,
            ..HomeTodo::default()
        },
    )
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
