//! Limit warnings: when to warn at 80% and 95%, the remembered "already warned" state, and the migration from the old page store.

use crate::usage::LimitWindow;
use serde_json::{json, Map, Value};

/// A reset is a reading whose reset time moved on by more than this (a jitter of seconds is not a new window).
pub const RESET_JUMP_MS: i64 = 10 * 60_000;

/// A previous warning for one agent and window.
#[derive(Clone, Debug, PartialEq)]
pub struct WarnedWindow {
    /// Reset time associated with the warning.
    pub resets_at: Option<i64>,
    /// Highest warning threshold already delivered.
    pub threshold: u8,
}

/// One reading to judge: the agent, its window, and whether the reading is stale (stale never warns).
pub type LimitReading = (String, LimitWindow, bool);

/// Detects warnings at 80% and 95%, once per reset window, and rearms below 80%.
/// Returns the new warned map and the windows to warn about now.
pub fn detect_warnings(
    previous: &Map<String, Value>,
    readings: &[LimitReading],
) -> (Map<String, Value>, Vec<(String, LimitWindow)>) {
    let mut warned = previous.clone();
    let mut fire = Vec::new();
    for (agent, window, stale) in readings {
        if *stale
            || !matches!(agent.as_str(), "claude" | "codex")
            || !matches!(window.key.as_str(), "five_hour" | "seven_day")
            || !window.percent.is_finite()
        {
            continue;
        }
        let id = format!("{agent}:{}", window.key);
        let known = warned.get(&id).and_then(read_warned);
        let threshold = threshold_for(window.percent);
        if threshold == 0 {
            warned.remove(&id);
            continue;
        }
        let same = known
            .as_ref()
            .is_some_and(|item| same_window(item.resets_at, window.resets_at));
        if let Some(item) = known
            .as_ref()
            .filter(|item| same && item.threshold >= threshold)
        {
            if item.resets_at.is_none() && window.resets_at.is_some() {
                warned.insert(id, warned_json(window.resets_at, item.threshold));
            }
            continue;
        }
        fire.push((agent.clone(), window.clone()));
        let reset = window
            .resets_at
            .or_else(|| known.filter(|_| same).and_then(|item| item.resets_at));
        warned.insert(id, warned_json(reset, threshold));
    }
    (warned, fire)
}

fn threshold_for(percent: f64) -> u8 {
    if percent >= 95.0 {
        95
    } else if percent >= 80.0 {
        80
    } else {
        0
    }
}

fn same_window(known: Option<i64>, now: Option<i64>) -> bool {
    match (known, now) {
        (Some(known), Some(now)) => now - known <= RESET_JUMP_MS,
        _ => true,
    }
}

fn warned_json(resets_at: Option<i64>, threshold: u8) -> Value {
    json!({"resetsAt": resets_at, "threshold": threshold})
}

fn read_warned(value: &Value) -> Option<WarnedWindow> {
    let resets_at = match value.get("resetsAt")? {
        Value::Null => None,
        Value::Number(number) => Some(number.as_i64()?),
        _ => return None,
    };
    let threshold = value.get("threshold").and_then(Value::as_u64).unwrap_or(80);
    if !matches!(threshold, 80 | 95) {
        return None;
    }
    Some(WarnedWindow {
        resets_at,
        threshold: u8::try_from(threshold).ok()?,
    })
}

/// Cleans a stored warned map: only claude and codex five-hour and weekly windows, finite positive reset times, thresholds 80 or 95.
pub fn sanitize_warned_windows(value: &Value) -> Map<String, Value> {
    let Some(raw) = value.as_object() else {
        return Map::new();
    };
    let mut clean = Map::new();
    for agent in ["claude", "codex"] {
        for key in ["five_hour", "seven_day"] {
            let id = format!("{agent}:{key}");
            let Some(entry) = raw.get(&id).and_then(Value::as_object) else {
                continue;
            };
            let resets_at = entry.get("resetsAt").cloned().unwrap_or(Value::Null);
            let valid_reset = match &resets_at {
                Value::Null => true,
                Value::Number(number) => number
                    .as_f64()
                    .is_some_and(|value| value.is_finite() && value > 0.0),
                _ => false,
            };
            let threshold = entry.get("threshold");
            if !valid_reset
                || threshold.is_some_and(|value| !matches!(value.as_u64(), Some(80 | 95)))
            {
                continue;
            }
            let threshold = if threshold.and_then(Value::as_u64) == Some(95) {
                95
            } else {
                80
            };
            clean.insert(id, warned_json_value(resets_at, threshold));
        }
    }
    clean
}

fn warned_json_value(resets_at: Value, threshold: u64) -> Value {
    json!({"resetsAt": resets_at, "threshold": threshold})
}

/// Folds the old page-stored warnings into the current map. Returns the merged map only when it gained entries
/// (current entries win), so the caller saves only when something changed.
pub fn migrate_limit_warnings(
    current: &Map<String, Value>,
    legacy: &Value,
) -> Option<Map<String, Value>> {
    let old = sanitize_warned_windows(legacy);
    if old.is_empty() {
        return None;
    }
    let mut merged = old;
    for (key, value) in current {
        merged.insert(key.clone(), value.clone());
    }
    (merged.len() != current.len()).then_some(merged)
}
