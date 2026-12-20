//! Tests for the quota adapter: the window's account readings become the engine's limit store. Only Claude has a reading here, and a
//! provider without one has no entry, so its workers wait as in Electron.

use std::sync::{Arc, Mutex};

use dawsha_accounts::{LimitEntry, LimitWindow};
use dawsha_desktop::missions_ui::quota::{
    replace, snapshot, store_from_accounts, Readings, CLAUDE,
};
use dawsha_missions::quota::{provider_limits, LimitState, LimitStore, STALE_MS};

const NOW: i64 = 1_800_000_000_000;

fn reading(at: i64, percent: f64, resets_at: Option<i64>) -> LimitEntry {
    LimitEntry {
        at,
        windows: vec![LimitWindow {
            key: "five_hour".into(),
            label: "5 hour".into(),
            percent,
            resets_at,
        }],
    }
}

fn readings() -> Readings {
    Arc::new(Mutex::new(LimitStore::new()))
}

#[test]
fn no_account_reading_leaves_every_provider_without_a_reading() {
    let store = store_from_accounts(None);
    assert!(store.is_empty());
    let limits = provider_limits(&store, CLAUDE, NOW);
    assert_eq!(limits.state, LimitState::None);
    assert!(limits.windows.is_empty());
}

#[test]
fn a_claude_reading_becomes_a_fresh_entry_with_its_windows() {
    let entry = reading(NOW - 1_000, 42.5, Some(NOW + 3_600_000));
    let store = store_from_accounts(Some(&entry));
    let limits = provider_limits(&store, CLAUDE, NOW);
    assert_eq!(limits.state, LimitState::Fresh);
    assert_eq!(limits.at, Some(NOW - 1_000));
    assert_eq!(limits.windows.len(), 1);
    assert_eq!(limits.windows[0].key, "five_hour");
    assert_eq!(limits.windows[0].label, "5 hour");
    assert_eq!(limits.windows[0].percent, 42.5);
    assert_eq!(limits.windows[0].resets_at, Some(NOW + 3_600_000));
    assert!(provider_limits(&store, "codex", NOW).windows.is_empty());
}

#[test]
fn a_reading_older_than_the_stale_limit_is_stale_to_the_engine() {
    let entry = reading(NOW - STALE_MS - 1, 10.0, None);
    let store = store_from_accounts(Some(&entry));
    assert_eq!(
        provider_limits(&store, CLAUDE, NOW).state,
        LimitState::Stale
    );
}

#[test]
fn replacing_the_readings_with_none_clears_claude() {
    let shared = readings();
    replace(&shared, Some(&reading(NOW, 5.0, None)));
    assert!(snapshot(&shared).contains_key(CLAUDE));
    replace(&shared, None);
    assert!(snapshot(&shared).is_empty());
}

#[test]
fn a_snapshot_is_a_copy_the_engine_keeps_while_the_window_moves_on() {
    let shared = readings();
    replace(&shared, Some(&reading(NOW, 5.0, None)));
    let before = snapshot(&shared);
    replace(&shared, Some(&reading(NOW + 1, 60.0, None)));
    assert_eq!(before[CLAUDE].windows[0].percent, 5.0);
    assert_eq!(snapshot(&shared)[CLAUDE].windows[0].percent, 60.0);
}
