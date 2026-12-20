//! Tests for the Codex and Antigravity readings the window hands to Missions next to Claude's, and the Home cards built from them.

use std::sync::{Arc, Mutex};

use dawsha_accounts::{LimitEntry, LimitWindow};
use dawsha_agents::other_limits::KnownLimits;
use dawsha_desktop::home_limits::{agent_cards, is_stale, STALE_AFTER_MS};
use dawsha_desktop::missions_ui::quota::{
    replace, replace_other, snapshot, Readings, AGY, CLAUDE, CODEX,
};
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

#[test]
fn a_provider_without_a_reading_loses_its_entry() {
    let shared = readings();
    replace_other(
        &shared,
        &KnownLimits {
            codex: Some(entry(NOW, vec![window("five_hour", 1.0, None)])),
            agy: Some(entry(NOW, vec![window("gemini_week", 2.0, None)])),
        },
    );
    replace_other(
        &shared,
        &KnownLimits {
            codex: None,
            agy: Some(entry(NOW, vec![window("gemini_week", 3.0, None)])),
        },
    );
    let store = snapshot(&shared);
    assert!(!store.contains_key(CODEX));
    assert_eq!(store[AGY].windows[0].percent, 3.0);
}

#[test]
fn claude_and_the_other_providers_are_replaced_independently() {
    let shared = readings();
    replace(
        &shared,
        Some(&entry(NOW, vec![window("five_hour", 5.0, None)])),
    );
    replace_other(
        &shared,
        &KnownLimits {
            codex: Some(entry(NOW, vec![window("five_hour", 6.0, None)])),
            agy: None,
        },
    );
    replace(&shared, None);
    let store = snapshot(&shared);
    assert!(!store.contains_key(CLAUDE));
    assert_eq!(store[CODEX].windows[0].percent, 6.0);
}

#[test]
fn home_cards_list_codex_then_antigravity_only_when_they_have_windows() {
    assert!(agent_cards(None, NOW).is_empty());
    let known = KnownLimits {
        codex: Some(entry(
            NOW,
            vec![window("five_hour", 30.0, Some(NOW + 60_000))],
        )),
        agy: Some(entry(NOW, vec![])),
    };
    let cards = agent_cards(Some(&known), NOW);
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].name, "Codex");
    assert!(!cards[0].active && !cards[0].needs_login && !cards[0].stale);
    assert_eq!(cards[0].lead.as_ref().map(|lead| lead.percent), Some(30));

    let both = KnownLimits {
        codex: known.codex.clone(),
        agy: Some(entry(NOW, vec![window("gemini_week", 80.0, None)])),
    };
    let names: Vec<String> = agent_cards(Some(&both), NOW)
        .into_iter()
        .map(|card| card.name)
        .collect();
    assert_eq!(names, ["Codex", "Antigravity"]);
}

#[test]
fn a_reading_is_stale_by_age_or_once_every_window_has_reset() {
    let windows = vec![window("five_hour", 10.0, Some(NOW + 60_000))];
    assert!(!is_stale(&entry(NOW, windows.clone()), NOW));
    assert!(is_stale(
        &entry(NOW - STALE_AFTER_MS - 1, windows.clone()),
        NOW
    ));
    let reset = vec![window("five_hour", 10.0, Some(NOW - 1))];
    assert!(is_stale(&entry(NOW, reset), NOW));
    let no_reset = vec![window("gemini_week", 10.0, None)];
    assert!(!is_stale(&entry(NOW, no_reset), NOW));
}

#[test]
fn a_stale_agent_card_is_marked() {
    let known = KnownLimits {
        codex: Some(entry(
            NOW - STALE_AFTER_MS - 1,
            vec![window("five_hour", 10.0, None)],
        )),
        agy: None,
    };
    let cards = agent_cards(Some(&known), NOW);
    assert!(cards[0].stale);
}
