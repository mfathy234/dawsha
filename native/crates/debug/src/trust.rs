//! Approval of committed run configurations (trustStore.ts): a hash over exactly what a run would execute, per checkout.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::store_file::{folder_key, read_json, write_atomic};

const MAX_ENTRIES: usize = 2000;

/// The fields a run executes: command, arguments, working folder and environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedFields {
    pub command: String,
    pub args: String,
    pub cwd: String,
    pub env: Vec<(String, String)>,
}

/// One SHA-256 over the fields; environment order does not matter.
pub fn config_hash(config: &TrustedFields) -> String {
    let mut env: Vec<&(String, String)> = config.env.iter().collect();
    env.sort_by(|a, b| a.0.cmp(&b.0));
    let env_json: Vec<Value> = env.iter().map(|(key, value)| json!([key, value])).collect();
    let payload = json!([config.command, config.args, config.cwd, env_json]).to_string();
    let digest = Sha256::digest(payload.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn is_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Approved hashes, one per checkout and configuration. Changes are kept in memory until `flush`.
pub struct TrustStore {
    file: PathBuf,
    entries: Mutex<Option<BTreeMap<String, String>>>,
    dirty: Mutex<bool>,
}

fn key_of(folder: &str, id: &str) -> String {
    format!("{}\0{id}", folder_key(folder))
}

impl TrustStore {
    /// A store kept in `file`.
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            entries: Mutex::new(None),
            dirty: Mutex::new(false),
        }
    }

    fn with_entries<R>(&self, work: impl FnOnce(&mut BTreeMap<String, String>) -> R) -> R {
        let mut guard = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.is_none() {
            let mut loaded = BTreeMap::new();
            if let Some(trusted) = read_json(&self.file)
                .and_then(|value| value.get("trusted").and_then(Value::as_object).cloned())
            {
                for (key, value) in trusted.into_iter().take(MAX_ENTRIES) {
                    if let Some(hash) = value.as_str().filter(|hash| is_hash(hash)) {
                        loaded.insert(key, hash.to_string());
                    }
                }
            }
            *guard = Some(loaded);
        }
        let entries = guard.get_or_insert_with(BTreeMap::new);
        work(entries)
    }

    /// The approved hash of a configuration, if any.
    pub fn get(&self, folder: &str, id: &str) -> Option<String> {
        let key = key_of(folder, id);
        self.with_entries(|entries| entries.get(&key).cloned())
    }

    /// Approves a configuration with `hash`.
    pub fn set(&self, folder: &str, id: &str, hash: &str) {
        let key = key_of(folder, id);
        self.with_entries(|entries| {
            entries.insert(key, hash.to_string());
        });
        *self
            .dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
    }

    /// Writes approvals if they changed since the last write.
    pub fn flush(&self) {
        let mut dirty = self
            .dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !*dirty {
            return;
        }
        let text = self.with_entries(|entries| {
            let map: Map<String, Value> = entries
                .iter()
                .map(|(key, hash)| (key.clone(), json!(hash)))
                .collect();
            json!({ "trusted": map }).to_string()
        });
        if write_atomic(&self.file, &text).is_ok() {
            *dirty = false;
        }
    }
}
