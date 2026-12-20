//! Reads the current plan progress from a session inventory snapshot.

use serde_json::Value;
use std::fs;
use std::io;
use std::path::Path;

/// A to-do list snapshot suitable for the window poller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// Number of completed steps.
    pub done: usize,
    /// Number of steps in the list.
    pub total: usize,
    /// Active step label, or the first unfinished step text.
    pub current: String,
}

/// Reads `{steps:[{text,status,active}]}` from a session state file.
pub fn read(path: &Path) -> io::Result<Progress> {
    let text = fs::read_to_string(path)?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let steps = value
        .get("steps")
        .and_then(Value::as_array)
        .or_else(|| value.pointer("/plan/steps").and_then(Value::as_array));
    let Some(steps) = steps else {
        return Ok(Progress {
            done: 0,
            total: 0,
            current: String::new(),
        });
    };
    let done = steps
        .iter()
        .filter(|step| step.get("status").and_then(Value::as_str) == Some("completed"))
        .count();
    let current = steps
        .iter()
        .find(|step| step.get("status").and_then(Value::as_str) == Some("in_progress"))
        .or_else(|| {
            steps
                .iter()
                .find(|step| step.get("status").and_then(Value::as_str) != Some("completed"))
        })
        .and_then(|step| {
            step.get("active")
                .and_then(Value::as_str)
                .or_else(|| step.get("text").and_then(Value::as_str))
        })
        .unwrap_or("")
        .to_string();
    Ok(Progress {
        done,
        total: steps.len(),
        current,
    })
}
