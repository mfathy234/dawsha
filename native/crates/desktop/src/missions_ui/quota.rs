//! The quota readings the Missions engine checks before it starts a worker. The window's account readings are the source: the
//! active Claude account's newest limit windows. A provider with no reading has no entry, so its workers wait, as in Electron.

use std::sync::{Arc, Mutex};

use dawsha_accounts::LimitEntry as AccountLimits;
use dawsha_missions::quota::{LimitEntry, LimitStore, LimitWindow};

/// The provider id Claude's readings are kept under in the limit store.
pub const CLAUDE: &str = "claude";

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

/// Replaces the shared readings with the window's latest account readings. A read that found no reading clears Claude's entry.
pub fn replace(readings: &Readings, claude: Option<&AccountLimits>) {
    let next = store_from_accounts(claude);
    *readings.lock().unwrap_or_else(|e| e.into_inner()) = next;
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
