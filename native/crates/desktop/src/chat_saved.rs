//! What the chats keep across restarts: which agents took turns in a chat, the messages sent from each box and the chosen
//! effort. A file that cannot be understood is kept aside, never written over.

use serde_json::{json, Map, Value};
use std::io;
use std::path::Path;

const FILE_MAX: u64 = 4 * 1024 * 1024;
pub const RELAYS_MAX: usize = 50;
pub const BOXES_MAX: usize = 100;

/// One agent's stretch of a relay.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leg {
    pub agent: String,
    pub conversation: String,
    pub folder: String,
    pub part: Option<usize>,
    pub divider: Option<String>,
    pub seen: usize,
    /// The model's maker, id and name, when the chat set one.
    pub model: Option<[String; 3]>,
    /// The name shown over its answers, kept because a chat can start on a model the agent picked itself.
    pub shown: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relay {
    pub id: String,
    pub legs: Vec<Leg>,
    /// The chat's name, kept while other agents answer.
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sent {
    pub conversation: String,
    pub history: Vec<String>,
    pub effort: Option<String>,
    pub model: Option<[String; 3]>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    /// The model last picked in each project folder.
    pub last: Vec<(String, [String; 3])>,
    pub relays: Vec<Relay>,
    pub boxes: Vec<Sent>,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn number(value: &Value, key: &str) -> Option<usize> {
    let found = value.get(key).and_then(Value::as_u64)?;
    usize::try_from(found).ok()
}

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn model(value: &Value) -> Option<[String; 3]> {
    let parts: Vec<String> = list(value, "model")
        .filter_map(|part| part.as_str().map(str::to_owned))
        .collect();
    parts.try_into().ok()
}

fn leg(value: &Value) -> Option<Leg> {
    Some(Leg {
        agent: text(value, "agent")?,
        conversation: text(value, "conversation")?,
        folder: text(value, "folder")?,
        part: number(value, "part"),
        divider: text(value, "divider"),
        shown: text(value, "shown"),
        seen: number(value, "seen").unwrap_or(0),
        model: model(value),
    })
}

fn parse(bytes: &[u8]) -> Option<Saved> {
    let root: Value = serde_json::from_slice(bytes).ok()?;
    root.as_object()?;
    let relays = list(&root, "relays").filter_map(|relay| {
        Some(Relay {
            id: text(relay, "id")?,
            legs: list(relay, "legs").filter_map(leg).collect(),
            title: text(relay, "title"),
        })
    });
    let boxes = list(&root, "boxes").filter_map(|held| {
        Some(Sent {
            conversation: text(held, "conversation")?,
            history: list(held, "history")
                .filter_map(|line| line.as_str().map(str::to_owned))
                .collect(),
            effort: text(held, "effort"),
            model: model(held),
        })
    });
    let last = list(&root, "last").filter_map(|held| Some((text(held, "folder")?, model(held)?)));
    Some(Saved {
        last: last.collect(),
        relays: relays.collect(),
        boxes: boxes.collect(),
    })
}

pub fn encode(saved: &Saved) -> String {
    let relays: Vec<Value> = saved
        .relays
        .iter()
        .map(|relay| {
            let legs: Vec<Value> = relay
                .legs
                .iter()
                .map(|leg| {
                    json!({"agent": leg.agent, "conversation": leg.conversation, "folder": leg.folder,
                        "part": leg.part, "divider": leg.divider, "seen": leg.seen, "model": leg.model, "shown": leg.shown})
                })
                .collect();
            json!({"id": relay.id, "legs": legs, "title": relay.title})
        })
        .collect();
    let boxes: Vec<Value> = saved
        .boxes
        .iter()
        .map(|held| {
            json!({"conversation": held.conversation, "history": held.history, "effort": held.effort, "model": held.model})
        })
        .collect();
    let mut root = Map::new();
    let last: Vec<Value> = saved
        .last
        .iter()
        .map(|(folder, model)| json!({"folder": folder, "model": model}))
        .collect();
    root.insert("last".into(), Value::Array(last));
    root.insert("relays".into(), Value::Array(relays));
    root.insert("boxes".into(), Value::Array(boxes));
    Value::Object(root).to_string()
}

/// The saved chats. None means the file is there and must not be written over.
pub fn load(file: &Path) -> Option<Saved> {
    let length = match std::fs::metadata(file) {
        Ok(found) => found.len(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(Saved::default()),
        Err(_) => return None,
    };
    if length <= FILE_MAX {
        if let Some(saved) = parse(&std::fs::read(file).ok()?) {
            return Some(saved);
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis());
    let mut kept = file.as_os_str().to_owned();
    kept.push(format!(".unreadable-{stamp}"));
    std::fs::rename(file, kept).ok()?;
    Some(Saved::default())
}
