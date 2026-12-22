//! Validates and atomically saves remembered worker links.

use crate::workers::AgentKind;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// A persisted parent-child relationship. It contains identifiers and a start time only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRecord {
    /// Child agent kind.
    pub child_agent: AgentKind,
    /// Child session id.
    pub child_id: String,
    /// Parent agent kind.
    pub parent_agent: AgentKind,
    /// Parent session id.
    pub parent_id: String,
    /// Start time in Unix milliseconds.
    pub started_at_ms: i64,
}

impl LinkRecord {
    /// Creates a link after validating both ids and the timestamp.
    pub fn new(
        child_agent: AgentKind,
        child_id: &str,
        parent_agent: AgentKind,
        parent_id: &str,
        started_at_ms: i64,
    ) -> Option<Self> {
        (valid_id(child_id)
            && valid_id(parent_id)
            && started_at_ms >= 0
            && !(child_agent == parent_agent && child_id == parent_id))
            .then(|| Self {
                child_agent,
                child_id: child_id.to_string(),
                parent_agent,
                parent_id: parent_id.to_string(),
                started_at_ms,
            })
    }
}

/// In-memory validated worker links.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkFile {
    records: Vec<LinkRecord>,
}

impl LinkFile {
    /// Links ordered oldest to newest, at most 500.
    pub fn records(&self) -> &[LinkRecord] {
        &self.records
    }
    /// Adds or replaces a child link and keeps the newest 500 records.
    pub fn push(&mut self, record: LinkRecord) {
        self.records.retain(|old| {
            !(old.child_agent == record.child_agent && old.child_id == record.child_id)
        });
        self.records.push(record);
        self.records.sort_by_key(|entry| entry.started_at_ms);
        if self.records.len() > 500 {
            self.records.drain(..self.records.len() - 500);
        }
    }
    /// Encodes links as a compact JSON document.
    pub fn to_json(&self) -> String {
        let links = self.records.iter().map(|link| json!({"child_agent":link.child_agent.text(),"child_id":link.child_id,"parent_agent":link.parent_agent.text(),"parent_id":link.parent_id,"started_at_ms":link.started_at_ms})).collect::<Vec<_>>();
        json!({"links":links}).to_string()
    }
    /// Parses and validates a saved link document; invalid entries are ignored.
    pub fn from_json(text: &str) -> Self {
        let mut out = Self::default();
        let Some(links) = serde_json::from_str::<Value>(text)
            .ok()
            .and_then(|value| value.get("links").and_then(Value::as_array).cloned())
        else {
            return out;
        };
        for item in links {
            let Some(child_agent) = item
                .get("child_agent")
                .and_then(Value::as_str)
                .and_then(parse_kind)
            else {
                continue;
            };
            let Some(parent_agent) = item
                .get("parent_agent")
                .and_then(Value::as_str)
                .and_then(parse_kind)
            else {
                continue;
            };
            let Some(child_id) = item.get("child_id").and_then(Value::as_str) else {
                continue;
            };
            let Some(parent_id) = item.get("parent_id").and_then(Value::as_str) else {
                continue;
            };
            let Some(at) = item.get("started_at_ms").and_then(Value::as_i64) else {
                continue;
            };
            if let Some(record) =
                LinkRecord::new(child_agent, child_id, parent_agent, parent_id, at)
            {
                out.push(record);
            }
        }
        out
    }
    /// Loads a link file from the caller-provided data folder.
    pub fn load(data_dir: &Path) -> Result<Self, String> {
        let root = match fs::canonicalize(data_dir) {
            Ok(root) => root,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(_) => return Err("The worker links folder could not be resolved.".to_string()),
        };
        let path = root.join("agent-worker-links.json");
        let resolved = match fs::canonicalize(&path) {
            Ok(path) if path.starts_with(&root) => path,
            Ok(_) => return Err("The worker links file is outside its data folder.".to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(_) => return Err("The worker links file could not be resolved.".to_string()),
        };
        match fs::read_to_string(resolved) {
            Ok(text) => Ok(Self::from_json(&text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(_) => Err("The worker links could not be read.".to_string()),
        }
    }
    /// Atomically saves the link file under the caller-provided data folder.
    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(data_dir)
            .map_err(|_| "The worker links folder could not be created.".to_string())?;
        let root = fs::canonicalize(data_dir)
            .map_err(|_| "The worker links folder could not be resolved.".to_string())?;
        let path = root.join("agent-worker-links.json");
        if let Ok(resolved) = fs::canonicalize(&path) {
            if !resolved.starts_with(&root) {
                return Err("The worker links file is outside its data folder.".to_string());
            }
        }
        let temp = temp_path(&path);
        let mut handle = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|_| "The worker links temporary file could not be created.".to_string())?;
        use std::io::Write;
        if handle
            .write_all(self.to_json().as_bytes())
            .and_then(|()| handle.sync_all())
            .is_err()
        {
            drop(handle);
            fs::remove_file(&temp)
                .map_err(|_| "The worker links could not be written or cleaned up.".to_string())?;
            return Err("The worker links could not be written.".to_string());
        }
        drop(handle);
        if fs::rename(&temp, &path).is_err() {
            fs::remove_file(&temp)
                .map_err(|_| "The worker links could not be saved or cleaned up.".to_string())?;
            return Err("The worker links could not be saved.".to_string());
        }
        Ok(())
    }
}

fn temp_path(path: &Path) -> PathBuf {
    path.with_extension(format!("tmp-{}", std::process::id()))
}
fn parse_kind(text: &str) -> Option<AgentKind> {
    match text {
        "claude" => Some(AgentKind::Claude),
        "codex" => Some(AgentKind::Codex),
        _ => None,
    }
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
