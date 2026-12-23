//! Encrypts machine-local HTTP state before writing it outside the project workspace.

use crate::{atomic_json, read_json};
use serde_json::{json, Map, Value};
use std::path::Path;

/// Electron's maximum retained HTTP history entries.
pub const MACHINE_HISTORY_LIMIT: usize = 5_000;
/// Electron's maximum retained collection run records.
pub const MACHINE_RUN_LIMIT: usize = 50;

/// Reads saved HTTP tabs from machine state in the Electron-compatible shape.
pub fn load_tabs(state: &Value) -> Value {
    let tabs = state
        .get("tabs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let saved = state.get("activeTab").and_then(Value::as_str);
    let active = saved
        .filter(|id| {
            tabs.iter()
                .any(|tab| tab.get("id").and_then(Value::as_str) == Some(*id))
        })
        .map_or_else(
            || {
                tabs.first()
                    .and_then(|tab| tab.get("id"))
                    .cloned()
                    .unwrap_or(Value::Null)
            },
            |id| Value::String(id.to_owned()),
        );
    json!({"tabs":tabs,"activeId":active})
}

/// Replaces saved HTTP tabs in machine state after validating the saved tab container.
pub fn save_tabs(state: &mut Value, tabs: &Value) -> Result<(), String> {
    let rows = tabs
        .get("tabs")
        .and_then(Value::as_array)
        .ok_or_else(|| "Saved HTTP tabs are invalid.".to_owned())?;
    if rows
        .iter()
        .any(|tab| tab.get("id").and_then(Value::as_str).is_none())
    {
        return Err("A saved HTTP tab is missing its id.".into());
    }
    if !tabs
        .get("activeId")
        .is_some_and(|value| value.is_null() || value.as_str().is_some())
    {
        return Err("The active HTTP tab id is invalid.".into());
    }
    state["tabs"] = Value::Array(rows.clone());
    state["activeTab"] = tabs.get("activeId").cloned().unwrap_or(Value::Null);
    Ok(())
}

/// Adds a finished run and its history entries, each once, newest first.
pub fn keep_run(state: &mut Value, record: Value, entries: &[Value], history_limit: usize) {
    if let Some(history) = state["history"].as_array_mut() {
        history.retain(|old| entries.iter().all(|entry| entry["id"] != old["id"]));
        history.splice(0..0, entries.iter().cloned());
        history.truncate(history_limit);
    }
    if let Some(runs) = state["runs"].as_array_mut() {
        runs.retain(|old| old["runId"] != record["runId"]);
        runs.insert(0, record);
        runs.truncate(MACHINE_RUN_LIMIT);
    }
}

/// Encrypts and decrypts machine-local JSON through the host application's secure store.
pub trait MachineCipher {
    /// Encrypts serialized state bytes.
    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String>;
    /// Decrypts bytes produced by `encrypt`.
    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String>;
}

/// Loads encrypted state, returning an empty object when no state file exists.
pub fn load_machine_state(path: &Path, cipher: &dyn MachineCipher) -> Result<Value, String> {
    let saved: Value = read_json(path, Value::Null)?;
    let Some(encoded) = saved.get("encrypted").and_then(Value::as_str) else {
        return Ok(normalize_machine_state(json!({})));
    };
    let bytes = decode_hex(encoded)?;
    let plaintext = cipher.decrypt(&bytes)?;
    let state = serde_json::from_slice(&plaintext)
        .map_err(|_| "The encrypted HTTP machine state is invalid.".to_owned())?;
    Ok(normalize_machine_state(state))
}

/// Encrypts and atomically saves machine-local state.
pub fn save_machine_state(
    path: &Path,
    state: &Value,
    cipher: &dyn MachineCipher,
) -> Result<(), String> {
    let normalized = normalize_machine_state(state.clone());
    let bytes = serde_json::to_vec(&normalized)
        .map_err(|_| "The HTTP machine state could not be encoded.".to_owned())?;
    let encrypted = cipher.encrypt(&bytes)?;
    atomic_json(path, &json!({"encrypted": encode_hex(&encrypted)}))
}

fn normalize_machine_state(state: Value) -> Value {
    let mut normalized = Map::from_iter([
        ("values".to_owned(), json!({})),
        ("activeEnvironmentId".to_owned(), Value::Null),
        ("cookies".to_owned(), json!([])),
        ("history".to_owned(), json!([])),
        ("tabs".to_owned(), json!([])),
        ("activeTab".to_owned(), Value::Null),
        ("responses".to_owned(), json!({})),
        ("trusted".to_owned(), json!([])),
        ("untrusted".to_owned(), json!([])),
        ("mocks".to_owned(), json!([])),
        ("runs".to_owned(), json!([])),
    ]);
    if let Some(saved) = state.as_object() {
        normalized.extend(saved.clone());
    }
    for (field, limit) in [
        ("history", MACHINE_HISTORY_LIMIT),
        ("runs", MACHINE_RUN_LIMIT),
    ] {
        if let Some(items) = normalized.get_mut(field).and_then(Value::as_array_mut) {
            items.truncate(limit);
        }
    }
    Value::Object(normalized)
}

fn encode_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        output.push(char::from(DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    output
}

fn decode_hex(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err("The encrypted HTTP machine state is malformed.".to_owned());
    }
    bytes
        .chunks(2)
        .map(|pair| {
            let high = hex_digit(pair[0])?;
            let low = hex_digit(pair[1])?;
            Ok((high << 4) | low)
        })
        .collect()
}

fn hex_digit(value: u8) -> Result<u8, String> {
    match value {
        b'0'..=b'9' => Ok(value - b'0'),
        b'a'..=b'f' => Ok(value - b'a' + 10),
        b'A'..=b'F' => Ok(value - b'A' + 10),
        _ => Err("The encrypted HTTP machine state is malformed.".to_owned()),
    }
}
