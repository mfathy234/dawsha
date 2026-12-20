use dawsha_accounts::{
    detect_warnings, migrate_limit_warnings, sanitize_warned_windows, LimitWindow,
};
use serde_json::{json, Map, Value};

fn reading(
    agent: &str,
    key: &str,
    percent: f64,
    resets_at: Option<i64>,
    stale: bool,
) -> (String, LimitWindow, bool) {
    (
        agent.to_string(),
        LimitWindow {
            key: key.to_string(),
            label: key.to_string(),
            percent,
            resets_at,
        },
        stale,
    )
}

#[test]
fn warns_at_eighty_and_again_at_ninety_five_but_not_twice_for_one_window() {
    let (warned, first) = detect_warnings(
        &Map::new(),
        &[reading("claude", "five_hour", 85.0, Some(1000), false)],
    );
    assert_eq!(first.len(), 1);
    let (warned, second) = detect_warnings(
        &warned,
        &[reading("claude", "five_hour", 96.0, Some(1000), false)],
    );
    assert_eq!(second.len(), 1);
    let (_, third) = detect_warnings(
        &warned,
        &[reading("claude", "five_hour", 97.0, Some(1000), false)],
    );
    assert!(third.is_empty());
}

#[test]
fn falling_below_eighty_rearms_the_warning() {
    let (warned, _) = detect_warnings(
        &Map::new(),
        &[reading("codex", "seven_day", 90.0, None, false)],
    );
    let (warned, none) =
        detect_warnings(&warned, &[reading("codex", "seven_day", 40.0, None, false)]);
    assert!(none.is_empty());
    assert!(!warned.contains_key("codex:seven_day"));
    let (_, again) = detect_warnings(&warned, &[reading("codex", "seven_day", 91.0, None, false)]);
    assert_eq!(again.len(), 1);
}

#[test]
fn a_new_reset_time_is_a_new_window() {
    let (warned, _) = detect_warnings(
        &Map::new(),
        &[reading("claude", "five_hour", 81.0, Some(1_000_000), false)],
    );
    let (_, same) = detect_warnings(
        &warned,
        &[reading(
            "claude",
            "five_hour",
            82.0,
            Some(1_000_000 + 30_000),
            false,
        )],
    );
    assert!(
        same.is_empty(),
        "a few seconds of jitter is the same window"
    );
    let (_, moved) = detect_warnings(
        &warned,
        &[reading(
            "claude",
            "five_hour",
            82.0,
            Some(1_000_000 + 3_600_000),
            false,
        )],
    );
    assert_eq!(moved.len(), 1);
}

#[test]
fn a_missing_reset_time_is_enriched_without_warning_again() {
    let (warned, _) = detect_warnings(
        &Map::new(),
        &[reading("claude", "seven_day", 85.0, None, false)],
    );
    let (warned, again) = detect_warnings(
        &warned,
        &[reading("claude", "seven_day", 86.0, Some(5_000), false)],
    );
    assert!(again.is_empty());
    assert_eq!(warned["claude:seven_day"]["resetsAt"], 5_000);
}

#[test]
fn stale_unknown_and_unwatched_readings_never_warn() {
    let readings = [
        reading("claude", "five_hour", 99.0, None, true),
        reading("shell", "five_hour", 99.0, None, false),
        reading("claude", "other_window", 99.0, None, false),
        reading("claude", "five_hour", f64::NAN, None, false),
    ];
    let (warned, fire) = detect_warnings(&Map::new(), &readings);
    assert!(fire.is_empty());
    assert!(warned.is_empty());
}

#[test]
fn sanitizing_keeps_only_known_windows_with_valid_thresholds() {
    let raw = json!({
        "claude:five_hour": {"resetsAt": 1000, "threshold": 95},
        "codex:seven_day": {"resetsAt": null, "threshold": 80},
        "claude:seven_day": {"resetsAt": -5, "threshold": 80},
        "codex:five_hour": {"resetsAt": 10, "threshold": 70},
        "shell:five_hour": {"resetsAt": 10, "threshold": 80}
    });
    let clean = sanitize_warned_windows(&raw);
    assert_eq!(clean.len(), 2);
    assert_eq!(
        clean["claude:five_hour"],
        json!({"resetsAt": 1000, "threshold": 95})
    );
    assert_eq!(
        clean["codex:seven_day"],
        json!({"resetsAt": null, "threshold": 80})
    );
    assert!(sanitize_warned_windows(&json!("nope")).is_empty());
}

#[test]
fn migration_adds_old_entries_and_lets_current_ones_win() {
    let mut current = Map::new();
    current.insert(
        "claude:five_hour".into(),
        json!({"resetsAt": 2000, "threshold": 80}),
    );
    let legacy = json!({
        "claude:five_hour": {"resetsAt": 1000, "threshold": 95},
        "codex:seven_day": {"resetsAt": null, "threshold": 80}
    });
    let merged = migrate_limit_warnings(&current, &legacy).expect("new entries should be merged");
    assert_eq!(merged.len(), 2);
    assert_eq!(merged["claude:five_hour"]["resetsAt"], 2000);
    let value: Value = Value::Object(merged);
    assert_eq!(value["codex:seven_day"]["threshold"], 80);
}

#[test]
fn migration_does_nothing_when_nothing_is_new() {
    let mut current = Map::new();
    current.insert(
        "claude:five_hour".into(),
        json!({"resetsAt": 2000, "threshold": 80}),
    );
    assert!(migrate_limit_warnings(&current, &json!({})).is_none());
    let legacy = json!({"claude:five_hour": {"resetsAt": 1000, "threshold": 95}});
    assert!(migrate_limit_warnings(&current, &legacy).is_none());
}
