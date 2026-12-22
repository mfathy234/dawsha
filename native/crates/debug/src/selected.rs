//! The last run configuration chosen per checkout, in a small file of its own (selectedStore.ts).

use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use crate::store_file::{folder_key, read_json, write_atomic};

const MAX_ENTRIES: usize = 200;

#[derive(Default)]
struct Loaded {
    entries: Option<Vec<(String, String)>>,
    dirty: bool,
}

/// Remembers the selected configuration of each folder, oldest entries dropped first.
pub struct SelectedStore {
    file: PathBuf,
    state: Mutex<Loaded>,
}

impl SelectedStore {
    /// A store kept in `file`.
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            state: Mutex::new(Loaded::default()),
        }
    }

    fn load(&self, state: &mut Loaded) {
        if state.entries.is_some() {
            return;
        }
        let entries: Vec<(String, String)> = read_json(&self.file)
            .and_then(|value| value.as_object().cloned())
            .map(|map| {
                map.into_iter()
                    .filter_map(|(key, value)| value.as_str().map(|id| (key, id.to_string())))
                    .take(MAX_ENTRIES)
                    .collect()
            })
            .unwrap_or_default();
        state.entries = Some(entries);
    }

    /// The configuration id chosen for a folder.
    pub fn get(&self, folder: &str) -> Option<String> {
        let key = folder_key(folder);
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.load(&mut state);
        state
            .entries
            .as_ref()?
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, id)| id.clone())
    }

    /// Chooses a configuration for a folder.
    pub fn set(&self, folder: &str, id: &str) {
        let key = folder_key(folder);
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.load(&mut state);
        let Some(entries) = state.entries.as_mut() else {
            return;
        };
        if entries
            .iter()
            .any(|(name, value)| *name == key && value == id)
        {
            return;
        }
        entries.retain(|(name, _)| *name != key);
        entries.push((key, id.to_string()));
        if entries.len() > MAX_ENTRIES {
            entries.remove(0);
        }
        state.dirty = true;
    }

    /// Writes the choices if they changed since the last write.
    pub fn flush(&self) -> std::io::Result<()> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !state.dirty {
            return Ok(());
        }
        let Some(entries) = state.entries.as_ref() else {
            return Ok(());
        };
        let map: Map<String, Value> = entries
            .iter()
            .map(|(key, id)| (key.clone(), json!(id)))
            .collect();
        let text = Value::Object(map).to_string();
        write_atomic(&self.file, &text)?;
        state.dirty = false;
        Ok(())
    }
}
