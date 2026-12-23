//! Tests for the Codex and Antigravity readings the window hands to Missions next to Claude's, and the Home cards built from them.

use std::sync::{Arc, Mutex};

use dawsha_accounts::{LimitEntry, LimitWindow};
use dawsha_agents::other_limits::KnownLimits;
use dawsha_desktop::missions_ui::quota::{replace_other, snapshot, Readings, AGY, CODEX};
use dawsha_missions::quota::{provider_limits, LimitState, LimitStore};

const NOW: i64 = 1_800_000_000_000;

fn window(key: &str, percent: f64, resets_at: Option<i64>) -> LimitWindow {
    LimitWindow {
        key: key.into(),
        label: key.into(),
        percent,
        resets_at,
    }
}

fn entry(at: i64, windows: Vec<LimitWindow>) -> LimitEntry {
    LimitEntry { at, windows }
}

fn readings() -> Readings {
    Arc::new(Mutex::new(LimitStore::new()))
}

#[test]
fn codex_and_antigravity_readings_reach_the_engine_under_their_providers() {
    let shared = readings();
    let known = KnownLimits {
        codex: Some(entry(NOW - 1_000, vec![window("five_hour", 40.0, None)])),
        agy: Some(entry(NOW - 1_000, vec![window("gemini_week", 75.0, None)])),
    };
    replace_other(&shared, &known);
    let store = snapshot(&shared);
    assert!(store.contains_key(CODEX));
    assert!(store.contains_key(AGY));
    assert_eq!(provider_limits(&store, CODEX, NOW).state, LimitState::Fresh);
    assert_eq!(provider_limits(&store, AGY, NOW).windows[0].percent, 75.0);
}
