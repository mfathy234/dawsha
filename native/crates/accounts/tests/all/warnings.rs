use dawsha_accounts::{detect_warnings, migrate_limit_warnings, LimitWindow};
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
