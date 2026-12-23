//! Tests for the quota adapter: the window's account readings become the engine's limit store. Only Claude has a reading here, and a
//! provider without one has no entry, so its workers wait as in Dawsha 1.

use dawsha_accounts::{LimitEntry, LimitWindow};
use dawsha_desktop::missions_ui::quota::{store_from_accounts, CLAUDE};
use dawsha_missions::quota::{provider_limits, LimitState, STALE_MS};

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
