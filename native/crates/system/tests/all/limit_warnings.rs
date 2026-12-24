//! Limit warnings, ported from the Dawsha 1 limit warning tests, plus the planning step of the monitor.
use dawsha_system::{
    detect_limit_warnings, sanitize_warned_windows, LimitReading, RateLimitWindow, WarnedWindows,
};
use serde_json::json;

fn win(percent: f64, resets_at: Option<i64>, key: &str) -> RateLimitWindow {
    RateLimitWindow {
        key: key.into(),
        label: key.into(),
        percent,
        resets_at,
        family: None,
    }
}

fn read(percent: f64, resets_at: Option<i64>, stale: bool) -> LimitReading {
    read_key(percent, resets_at, stale, "five_hour")
}

fn read_key(percent: f64, resets_at: Option<i64>, stale: bool, key: &str) -> LimitReading {
    LimitReading {
        agent: "claude".into(),
        window: win(percent, resets_at, key),
        stale,
    }
}

const RESET: i64 = 5_000_000;

fn run(steps: Vec<Vec<LimitReading>>, start: WarnedWindows) -> Vec<usize> {
    let mut warned = start;
    steps
        .iter()
        .map(|readings| {
            let result = detect_limit_warnings(&warned, readings);
            warned = result.warned;
            result.fire.len()
        })
        .collect()
}

#[test]
fn fires_once_when_a_window_rises_across_80_and_stays_quiet_while_it_stays_above() {
    let steps = vec![
        vec![read(60.0, Some(RESET), false)],
        vec![read(79.0, Some(RESET), false)],
        vec![read(80.0, Some(RESET), false)],
        vec![read(84.0, Some(RESET), false)],
        vec![read(94.0, Some(RESET), false)],
        vec![read(95.0, Some(RESET), false)],
        vec![read(99.0, Some(RESET), false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![0, 0, 1, 0, 0, 1, 0]);
}

#[test]
fn re_arms_when_the_window_resets() {
    let next = RESET + 5 * 3_600_000;
    let steps = vec![
        vec![read(85.0, Some(RESET), false)],
        vec![read(90.0, Some(next), false)],
    ];
    assert_eq!(run(steps, WarnedWindows::new()), vec![1, 1]);
}

#[test]
fn sanitizes_persisted_dedupe_state_discarding_unrelated_keys_and_malformed_entries() {
    let clean = sanitize_warned_windows(&json!({
        "claude:five_hour": {"resetsAt": null, "threshold": 95},
        "codex:seven_day": {"resetsAt": RESET},
        "claude:seven_day": {"resetsAt": "bad", "threshold": 95},
        "other": {"resetsAt": null}
    }));
    assert_eq!(clean.len(), 2);
    assert_eq!(clean["claude:five_hour"].threshold, 95);
    assert_eq!(clean["codex:seven_day"].resets_at, Some(RESET));
    assert_eq!(clean["codex:seven_day"].threshold, 80);
    assert!(sanitize_warned_windows(&json!(null)).is_empty());
    assert!(sanitize_warned_windows(&json!({
        "claude:five_hour": {"resetsAt": -5},
        "codex:five_hour": {"resetsAt": null, "threshold": 100}
    }))
    .is_empty());
}
