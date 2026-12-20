//! The quota readings the Missions engine checks before it starts a worker. Claude's reading comes from the window's accounts;
//! Codex's and Antigravity's come from the background limits reader. A provider with no reading has no entry, so its workers
//! wait, as in Electron.

use std::sync::{Arc, Mutex};

use dawsha_accounts::LimitEntry as AccountLimits;
use dawsha_agents::other_limits::KnownLimits;
use dawsha_missions::quota::{LimitEntry, LimitStore, LimitWindow};

/// The provider id Claude's readings are kept under in the limit store.
pub const CLAUDE: &str = "claude";
/// The provider id Codex's readings are kept under in the limit store.
pub const CODEX: &str = "codex";
/// The provider id Antigravity's readings are kept under in the limit store.
pub const AGY: &str = "agy";

/// The readings shared between the window, which updates them, and the engine, which reads them before each dispatch.
pub type Readings = Arc<Mutex<LimitStore>>;

/// The store the engine sees for the account readings the window holds: Claude's reading when there is one, nothing otherwise.
pub fn store_from_accounts(claude: Option<&AccountLimits>) -> LimitStore {
    let mut store = LimitStore::new();
    if let Some(entry) = claude {
        store.insert(CLAUDE.to_string(), limit_entry(entry));
    }
    store
}

/// Replaces Claude's shared reading with the window's latest account reading. A read that found no reading clears Claude's entry.
pub fn replace(readings: &Readings, claude: Option<&AccountLimits>) {
    let mut store = readings.lock().unwrap_or_else(|e| e.into_inner());
    set_entry(&mut store, CLAUDE, claude);
}

/// Replaces Codex's and Antigravity's shared readings with the latest known ones; a provider with no reading loses its entry.
pub fn replace_other(readings: &Readings, known: &KnownLimits) {
    let mut store = readings.lock().unwrap_or_else(|e| e.into_inner());
    set_entry(&mut store, CODEX, known.codex.as_ref());
    set_entry(&mut store, AGY, known.agy.as_ref());
}

fn set_entry(store: &mut LimitStore, provider: &str, entry: Option<&AccountLimits>) {
    match entry {
        Some(entry) => {
            store.insert(provider.to_string(), limit_entry(entry));
        }
        None => {
            store.remove(provider);
        }
    }
}

/// A copy of the shared readings as the engine reads them before a dispatch.
pub fn snapshot(readings: &Readings) -> LimitStore {
    readings
        .lock()
        .map(|store| store.clone())
        .unwrap_or_default()
}

fn limit_entry(entry: &AccountLimits) -> LimitEntry {
    LimitEntry {
        at: entry.at,
        windows: entry
            .windows
            .iter()
            .map(|window| LimitWindow {
                key: window.key.clone(),
                label: window.label.clone(),
                percent: window.percent,
                resets_at: window.resets_at,
            })
            .collect(),
    }
}
