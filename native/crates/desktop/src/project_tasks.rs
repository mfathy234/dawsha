//! The Projects page's tasks, saved under the settings key `tasks` in the shape Electron writes.

use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

const KEY: &str = "tasks";
const TASKS: usize = 300;
const TITLE: usize = 160;
const NOTE: usize = 4000;
const KEYS: usize = 100;
const EVENTS: usize = 300;
const EVENT_TEXT: usize = 500;

/// A commit or a note in a task's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub commit: bool,
    pub text: String,
    pub at: i64,
}

/// One task of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub note: String,
    pub created_at: i64,
    /// Linked sessions as `claude:<id>` or `codex:<id>`.
    pub session_keys: Vec<String>,
    pub events: Vec<Event>,
}

fn cut(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn is_session_key(key: &str) -> bool {
    key.split_once(':').is_some_and(|(agent, id)| {
        matches!(agent, "claude" | "codex") && !id.is_empty() && !id.contains(':')
    })
}

fn event(value: &Value) -> Option<Event> {
    let commit = match text(value, "kind")? {
        "commit" => true,
        "note" => false,
        _ => return None,
    };
    Some(Event {
        id: text(value, "id")?.to_string(),
        commit,
        text: cut(text(value, "text")?, EVENT_TEXT),
        at: value.get("at").and_then(Value::as_i64).unwrap_or(0),
    })
}

/// Reads the saved tasks; an entry without an id, project or title is left out.
pub fn parse(settings: &Map<String, Value>) -> Vec<Task> {
    let mut seen = BTreeSet::new();
    settings
        .get(KEY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let id = text(item, "id")?.to_string();
            let task = Task {
                project_id: text(item, "projectId")?.to_string(),
                title: cut(text(item, "title")?, TITLE),
                note: cut(text(item, "note").unwrap_or_default(), NOTE),
                created_at: item.get("createdAt").and_then(Value::as_i64).unwrap_or(0),
                session_keys: list(item, "sessionKeys")
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|key| is_session_key(key))
                    .take(KEYS)
                    .map(str::to_string)
                    .collect(),
                events: list(item, "events").iter().filter_map(event).collect(),
                id: id.clone(),
            };
            seen.insert(id).then_some(task)
        })
        .take(TASKS)
        .collect()
}

/// Puts the tasks into the settings object.
pub fn write(tasks: &[Task], settings: &mut Map<String, Value>) {
    let saved: Vec<Value> = tasks
        .iter()
        .map(|task| {
            let events: Vec<Value> = task
                .events
                .iter()
                .map(|event| {
                    json!({
                        "id": event.id,
                        "kind": if event.commit { "commit" } else { "note" },
                        "text": event.text,
                        "at": event.at,
                    })
                })
                .collect();
            json!({
                "id": task.id,
                "projectId": task.project_id,
                "title": task.title,
                "note": task.note,
                "createdAt": task.created_at,
                "sessionKeys": task.session_keys,
                "events": events,
            })
        })
        .collect();
    settings.insert(KEY.to_string(), Value::Array(saved));
}

impl Task {
    /// A new task, or None when the name is blank.
    pub fn new(id: String, project_id: &str, title: &str, now: i64) -> Option<Task> {
        let title = title.trim();
        (!title.is_empty()).then(|| Task {
            id,
            project_id: project_id.to_string(),
            title: cut(title, TITLE),
            note: String::new(),
            created_at: now,
            session_keys: Vec::new(),
            events: Vec::new(),
        })
    }

    /// The task with this goal.
    pub fn with_note(&self, note: &str) -> Task {
        Task {
            note: cut(note, NOTE),
            ..self.clone()
        }
    }

    /// The task with `key` linked, once.
    pub fn linked(&self, key: &str) -> Task {
        let mut next = self.clone();
        if is_session_key(key)
            && next.session_keys.len() < KEYS
            && !next.session_keys.iter().any(|k| k == key)
        {
            next.session_keys.push(key.to_string());
        }
        next
    }

    pub fn unlinked(&self, key: &str) -> Task {
        Task {
            session_keys: self
                .session_keys
                .iter()
                .filter(|k| *k != key)
                .cloned()
                .collect(),
            ..self.clone()
        }
    }

    /// The task with a new history entry; blank text adds nothing.
    pub fn with_event(&self, id: String, commit: bool, text: &str, now: i64) -> Task {
        let mut next = self.clone();
        let text = text.trim();
        if !text.is_empty() {
            next.events.push(Event {
                id,
                commit,
                text: cut(text, EVENT_TEXT),
                at: now,
            });
            let extra = next.events.len().saturating_sub(EVENTS);
            next.events.drain(..extra);
        }
        next
    }

    pub fn without_event(&self, id: &str) -> Task {
        Task {
            events: self.events.iter().filter(|e| e.id != id).cloned().collect(),
            ..self.clone()
        }
    }
}
