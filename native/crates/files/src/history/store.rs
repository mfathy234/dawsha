//! The local history store: one JSON file per project file under the app's data folder, written atomically when flushed.

use super::caps::{
    prune_entries, HistoryCaps, HistoryEntry, HistorySource, FILE_CAPS, MAX_SNAPSHOT_BYTES,
    PROJECT_MAX_BYTES,
};
use crate::folder_key::normalize_folder;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_CACHED: usize = 24;
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// What a new saved version records: who saved it, its label, and when (the clock when absent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordOptions {
    pub source: HistorySource,
    pub by: Option<String>,
    pub label: Option<String>,
    pub at: Option<u64>,
}

/// A saved version as the list shows it: without its text, with its size in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryListItem {
    pub id: String,
    pub at: u64,
    pub source: HistorySource,
    pub by: Option<String>,
    pub label: Option<String>,
    pub size: usize,
}

#[derive(Serialize, Deserialize)]
struct FileBody {
    entries: Vec<HistoryEntry>,
}

struct Loaded {
    dir: PathBuf,
    file: PathBuf,
    entries: Vec<HistoryEntry>,
    dirty: bool,
}

#[derive(Default)]
struct State {
    cache: HashMap<String, Loaded>,
    order: Vec<String>,
}

/// Saved versions of project files, kept under `root` (never in the project). Changes stay in memory until `flush`.
pub struct HistoryStore {
    root: PathBuf,
    caps: HistoryCaps,
    clock: Box<dyn Fn() -> u64 + Send + Sync>,
    state: Mutex<State>,
}

fn digest(value: &str) -> String {
    let hash = format!("{:x}", Sha1::digest(value.as_bytes()));
    hash[..20].to_string()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn base36(mut value: u64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if value == 0 {
        return "0".to_string();
    }
    let mut out = Vec::new();
    while value > 0 {
        out.push(DIGITS[usize::try_from(value % 36).unwrap_or(0)]);
        value /= 36;
    }
    out.reverse();
    String::from_utf8_lossy(&out).into_owned()
}

fn new_id(at: u64) -> String {
    let salt = COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u64::from(duration.subsec_nanos()))
        .unwrap_or(0);
    format!(
        "{}-{:06x}",
        base36(at),
        (nanos ^ salt.wrapping_mul(0x9E37_79B9)) & 0xff_ffff
    )
}

fn read_entries(file: &Path) -> Vec<HistoryEntry> {
    let Ok(text) = fs::read_to_string(file) else {
        return Vec::new();
    };
    let Ok(serde_json::Value::Object(body)) = serde_json::from_str::<serde_json::Value>(&text)
    else {
        return Vec::new();
    };
    let Some(serde_json::Value::Array(items)) = body.get("entries") else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| serde_json::from_value::<HistoryEntry>(item.clone()).ok())
        .collect()
}

impl HistoryStore {
    /// A store under `root` with the default file caps and the system clock.
    pub fn new(root: PathBuf) -> Self {
        Self::with_options(root, FILE_CAPS, Box::new(now_ms))
    }

    /// A store with the given caps and clock (milliseconds since the epoch).
    pub fn with_options(
        root: PathBuf,
        caps: HistoryCaps,
        clock: Box<dyn Fn() -> u64 + Send + Sync>,
    ) -> Self {
        Self {
            root,
            caps,
            clock,
            state: Mutex::new(State::default()),
        }
    }

    fn locate(&self, folder: &str, rel: &str) -> (String, PathBuf, PathBuf) {
        let dir = self.root.join(digest(&normalize_folder(folder)));
        let name = digest(&rel.replace('\\', "/"));
        let file = dir.join(format!("{name}.json"));
        (format!("{}/{name}", dir.display()), dir, file)
    }

    fn ensure_loaded(&self, state: &mut State, folder: &str, rel: &str) -> String {
        let (key, dir, file) = self.locate(folder, rel);
        if state.cache.contains_key(&key) {
            touch(&mut state.order, &key);
            return key;
        }
        let entries = read_entries(&file);
        state.cache.insert(
            key.clone(),
            Loaded {
                dir,
                file,
                entries,
                dirty: false,
            },
        );
        touch(&mut state.order, &key);
        evict(state);
        key
    }

    /// Saves a version of a file's text, unless it is too big or the same as the newest one. Returns whether one was kept.
    pub fn record(&self, folder: &str, rel: &str, text: &str, options: RecordOptions) -> bool {
        if text.len() > MAX_SNAPSHOT_BYTES {
            return false;
        }
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        let key = self.ensure_loaded(&mut state, folder, rel);
        let now = (self.clock)();
        let at = options.at.unwrap_or(now);
        let Some(loaded) = state.cache.get_mut(&key) else {
            return false;
        };
        if loaded.entries.last().is_some_and(|last| last.text == text) {
            return false;
        }
        let mut next = loaded.entries.clone();
        next.push(HistoryEntry {
            id: new_id(at),
            at,
            source: options.source,
            by: options.by,
            label: options.label,
            text: text.to_string(),
        });
        loaded.entries = prune_entries(&next, now, &self.caps);
        loaded.dirty = true;
        true
    }

    /// The saved versions of a file, newest first, without their text.
    pub fn list(&self, folder: &str, rel: &str) -> Vec<HistoryListItem> {
        let Ok(mut state) = self.state.lock() else {
            return Vec::new();
        };
        let key = self.ensure_loaded(&mut state, folder, rel);
        let Some(loaded) = state.cache.get(&key) else {
            return Vec::new();
        };
        loaded
            .entries
            .iter()
            .rev()
            .map(|entry| HistoryListItem {
                id: entry.id.clone(),
                at: entry.at,
                source: entry.source,
                by: entry.by.clone(),
                label: entry.label.clone(),
                size: entry.text.len(),
            })
            .collect()
    }

    /// The text of one saved version, or None when it is no longer kept.
    pub fn read(&self, folder: &str, rel: &str, id: &str) -> Option<String> {
        let mut state = self.state.lock().ok()?;
        let key = self.ensure_loaded(&mut state, folder, rel);
        let loaded = state.cache.get(&key)?;
        loaded
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.text.clone())
    }

    /// Whether any change is still waiting to be written.
    pub fn pending(&self) -> bool {
        self.state
            .lock()
            .map(|state| state.cache.values().any(|loaded| loaded.dirty))
            .unwrap_or(false)
    }

    /// Writes every changed file, one atomic rename each, then trims the project folders over their byte cap.
    /// A file that cannot be written stays changed for the next flush; the last such error is returned.
    pub fn flush(&self) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "The history store is unavailable.".to_string())?;
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut failure: Option<String> = None;
        for loaded in state.cache.values_mut().filter(|loaded| loaded.dirty) {
            match write_file(loaded) {
                Ok(()) => {
                    loaded.dirty = false;
                    if !dirs.contains(&loaded.dir) {
                        dirs.push(loaded.dir.clone());
                    }
                }
                Err(message) => failure = Some(message),
            }
        }
        for dir in &dirs {
            trim_project(dir, &mut state.cache);
        }
        failure.map_or(Ok(()), Err)
    }
}

fn touch(order: &mut Vec<String>, key: &str) {
    order.retain(|known| known != key);
    order.push(key.to_string());
}

fn evict(state: &mut State) {
    let mut at = 0;
    while state.cache.len() > MAX_CACHED && at < state.order.len() {
        let key = state.order[at].clone();
        if state.cache.get(&key).is_some_and(|loaded| loaded.dirty) {
            at += 1;
            continue;
        }
        state.cache.remove(&key);
        state.order.remove(at);
    }
}

fn write_file(loaded: &Loaded) -> Result<(), String> {
    fs::create_dir_all(&loaded.dir)
        .map_err(|error| format!("Could not create the history folder: {error}"))?;
    let body = serde_json::to_string(&FileBody {
        entries: loaded.entries.clone(),
    })
    .map_err(|error| error.to_string())?;
    let temp = loaded
        .file
        .with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, body).map_err(|error| format!("Could not write the history file: {error}"))?;
    fs::rename(&temp, &loaded.file)
        .map_err(|error| format!("Could not replace the history file: {error}"))
}

fn trim_project(dir: &Path, cache: &mut HashMap<String, Loaded>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = read
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| {
            entry.metadata().ok().map(|meta| {
                (
                    entry.path(),
                    meta.len(),
                    meta.modified().unwrap_or(UNIX_EPOCH),
                )
            })
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, size, _)| *size).sum();
    files.sort_by_key(|(_, _, modified)| *modified);
    for (path, size, _) in files {
        if total <= PROJECT_MAX_BYTES {
            return;
        }
        if fs::remove_file(&path).is_err() {
            continue;
        }
        total = total.saturating_sub(size);
        cache.retain(|_, loaded| loaded.file != path);
    }
}
