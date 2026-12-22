//! Prompts the person keeps under a name, offered in every chat's / list (Electron's `savedPrompts`).

use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const PROMPTS_MAX: usize = 50;
pub const NAME_MAX: usize = 60;
const TEXT_MAX: usize = 24_000;
const ID_MAX: usize = 80;
const SUGGEST_WORDS: usize = 7;
const SNIPPET: usize = 90;

/// One kept prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedPrompt {
    pub id: String,
    pub name: String,
    pub text: String,
}

/// What the open saved-prompt dialog asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Name the text typed after `/save`.
    Save { text: String },
    /// A new name for the prompt with this id.
    Rename { id: String },
    /// Whether to delete the prompt with this id.
    Delete { id: String },
}

/// The open dialog with what is typed in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialog {
    pub ask: Ask,
    pub name: String,
    pub error: Option<String>,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// The saved list from a settings file: entries without their own id, name and text are dropped.
pub fn sanitize(value: &Value) -> Vec<SavedPrompt> {
    let (mut ids, mut names) = (BTreeSet::new(), BTreeSet::new());
    let mut out = Vec::new();
    for entry in value.as_array().into_iter().flatten() {
        let part = |field: &str| entry.get(field).and_then(Value::as_str);
        let (Some(id), Some(name), Some(text)) = (part("id"), part("name"), part("text")) else {
            continue;
        };
        let id: String = id.trim().chars().take(ID_MAX).collect();
        let name: String = name.trim().chars().take(NAME_MAX).collect();
        let text: String = text.chars().take(TEXT_MAX).collect();
        let empty = id.is_empty() || name.is_empty() || text.trim().is_empty();
        if empty || ids.contains(&id) || names.contains(&key(&name)) {
            continue;
        }
        ids.insert(id.clone());
        names.insert(key(&name));
        out.push(SavedPrompt { id, name, text });
        if out.len() >= PROMPTS_MAX {
            break;
        }
    }
    out
}

pub fn to_value(prompts: &[SavedPrompt]) -> Value {
    Value::Array(
        prompts
            .iter()
            .map(|p| json!({ "id": p.id, "name": p.name, "text": p.text }))
            .collect(),
    )
}

/// What is wrong with a name, in words for the person typing it. `except` is the prompt renamed.
pub fn name_problem(name: &str, list: &[SavedPrompt], except: Option<&str>) -> Option<String> {
    if name.trim().is_empty() {
        return Some("Give the prompt a name.".into());
    }
    if name.trim().chars().count() > NAME_MAX {
        return Some(format!("Keep the name under {NAME_MAX} characters."));
    }
    list.iter()
        .any(|p| Some(p.id.as_str()) != except && key(&p.name) == key(name))
        .then(|| "A saved prompt already has that name.".into())
}

/// A starting name: the first few words of the first line that says something.
pub fn name_from(text: &str) -> String {
    let first = text.lines().find(|line| !line.trim().is_empty());
    let words: Vec<&str> = first
        .unwrap_or_default()
        .split_whitespace()
        .take(SUGGEST_WORDS)
        .collect();
    words.join(" ").chars().take(NAME_MAX).collect()
}

/// The text on one line, cut for a list.
pub fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(SNIPPET).collect()
}

/// The text a draft asks to keep: what follows a leading `/save`.
pub fn text_to_save(draft: &str) -> Option<&str> {
    let rest = draft.strip_prefix("/save")?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

/// An id no prompt in the list has.
pub fn new_id(list: &[SavedPrompt], now: u128) -> String {
    let mut id = format!("prompt-{now}");
    for n in 2.. {
        if list.iter().all(|p| p.id != id) {
            break;
        }
        id = format!("prompt-{now}-{n}");
    }
    id
}
