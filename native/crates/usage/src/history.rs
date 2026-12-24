//! The usage history Dawsha keeps between runs: the limit readings and the session costs Claude Code reported.
use crate::fields::{object, text};
use crate::time::to_millis;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Limit readings kept at most; the oldest are dropped first.
pub const MAX_LIMIT_READINGS: usize = 3000;
/// Session costs kept at most; the oldest are dropped first.
pub const MAX_COST_ENTRIES: usize = 600;
/// A reading is saved again after this long even when the percentages did not move.
pub const LIMIT_REREAD_MS: i64 = 15 * 60_000;

/// The percent each limit window stood at when it was read, and when it resets if known.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitReading {
    pub at: i64,
    pub windows: BTreeMap<String, f64>,
    pub resets: Option<BTreeMap<String, i64>>,
}

/// The cost a Claude Code session reported last.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionCost {
    pub at: i64,
    pub usd: f64,
    pub cwd: Option<String>,
}

/// The saved history: limit readings, oldest first, and the cost of each session by session id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsageHistory {
    pub limits: Vec<LimitReading>,
    pub costs: BTreeMap<String, SessionCost>,
}

/// One window of a status reading from Claude Code.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowReading {
    pub key: String,
    pub percent: f64,
    pub resets_at: Option<i64>,
}

/// One status line from a Claude Code session: its cost and its limit windows.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusReading {
    pub session_id: String,
    pub cwd: Option<String>,
    pub cost_usd: Option<f64>,
    pub received_at: i64,
    pub windows: Vec<WindowReading>,
}

/// Reads the saved history, dropping anything malformed. A file that is not an object gives an empty history.
pub fn sanitize_history(value: &Value) -> UsageHistory {
    let Some(root) = value.as_object() else {
        return UsageHistory::default();
    };
    let mut limits: Vec<LimitReading> = root
        .get("limits")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(limit_from_json).collect())
        .unwrap_or_default();
    let skip = limits.len().saturating_sub(MAX_LIMIT_READINGS);
    limits.drain(..skip);
    let costs = object(root.get("costs"))
        .map(|items| {
            items
                .iter()
                .filter_map(|(id, item)| cost_from_json(item).map(|cost| (id.clone(), cost)))
                .collect()
        })
        .unwrap_or_default();
    UsageHistory { limits, costs }
}

fn limit_from_json(item: &Value) -> Option<LimitReading> {
    let at = to_millis(item.get("at")?.as_f64()?)?;
    let raw = object(item.get("w"))?;
    let windows: BTreeMap<String, f64> = raw
        .iter()
        .filter_map(|(key, percent)| {
            percent
                .as_f64()
                .filter(|value| value.is_finite())
                .map(|value| (key.clone(), value.clamp(0.0, 100.0)))
        })
        .collect();
    if windows.is_empty() {
        return None;
    }
    let resets: BTreeMap<String, i64> = object(item.get("r"))
        .map(|items| {
            items
                .iter()
                .filter(|(key, _)| windows.contains_key(*key))
                .filter_map(|(key, at)| to_millis(at.as_f64()?).map(|value| (key.clone(), value)))
                .collect()
        })
        .unwrap_or_default();
    let resets = (!resets.is_empty()).then_some(resets);
    Some(LimitReading {
        at,
        windows,
        resets,
    })
}

fn cost_from_json(item: &Value) -> Option<SessionCost> {
    let at = to_millis(item.get("at")?.as_f64()?)?;
    let usd = item
        .get("usd")?
        .as_f64()
        .filter(|value| value.is_finite() && *value >= 0.0)?;
    Some(SessionCost {
        at,
        usd,
        cwd: text(item.get("cwd")),
    })
}

/// The history in the file's format: version 1, limit readings as `w` and `r` and costs by session id.
pub fn serialize_history(history: &UsageHistory) -> Value {
    let limits: Vec<Value> = history
        .limits
        .iter()
        .map(|reading| match &reading.resets {
            Some(resets) => json!({ "at": reading.at, "w": reading.windows, "r": resets }),
            None => json!({ "at": reading.at, "w": reading.windows }),
        })
        .collect();
    let costs: serde_json::Map<String, Value> = history
        .costs
        .iter()
        .map(|(id, cost)| {
            (
                id.clone(),
                json!({ "at": cost.at, "usd": cost.usd, "cwd": cost.cwd }),
            )
        })
        .collect();
    json!({ "v": 1, "limits": limits, "costs": costs })
}

fn windows_equal(a: &BTreeMap<String, f64>, b: &BTreeMap<String, f64>) -> bool {
    a.len() == b.len()
        && a.iter()
            .all(|(key, value)| value.round() == b.get(key).copied().unwrap_or(-1.0).round())
}

/// The history with the readings added. Returns None when nothing changed: a cost is kept when it differs and is not older, and a limit reading when it moved or the last one is old.
pub fn record_readings(history: &UsageHistory, readings: &[StatusReading]) -> Option<UsageHistory> {
    let mut limits = history.limits.clone();
    let mut costs = history.costs.clone();
    let mut changed = false;
    let mut sorted: Vec<&StatusReading> = readings.iter().collect();
    sorted.sort_by_key(|reading| reading.received_at);
    for reading in sorted {
        changed |= record_cost(&mut costs, reading);
        changed |= record_limits(&mut limits, reading);
    }
    if !changed {
        return None;
    }
    evict_oldest_costs(&mut costs);
    let skip = limits.len().saturating_sub(MAX_LIMIT_READINGS);
    limits.drain(..skip);
    Some(UsageHistory { limits, costs })
}

fn record_cost(costs: &mut BTreeMap<String, SessionCost>, reading: &StatusReading) -> bool {
    let Some(usd) = reading.cost_usd.filter(|value| *value >= 0.0) else {
        return false;
    };
    let store = match costs.get(&reading.session_id) {
        None => true,
        Some(known) => usd != known.usd && reading.received_at >= known.at,
    };
    if store {
        let cost = SessionCost {
            at: reading.received_at,
            usd,
            cwd: reading.cwd.clone(),
        };
        costs.insert(reading.session_id.clone(), cost);
    }
    store
}

fn record_limits(limits: &mut Vec<LimitReading>, reading: &StatusReading) -> bool {
    if reading.windows.is_empty() {
        return false;
    }
    let windows: BTreeMap<String, f64> = reading
        .windows
        .iter()
        .map(|window| (window.key.clone(), window.percent))
        .collect();
    let resets: BTreeMap<String, i64> = reading
        .windows
        .iter()
        .filter_map(|window| window.resets_at.map(|at| (window.key.clone(), at)))
        .collect();
    let last = limits.last();
    let fresh = last.is_none_or(|known| reading.received_at > known.at);
    let different = last.is_none_or(|known| {
        !windows_equal(&known.windows, &windows)
            || reading.received_at - known.at >= LIMIT_REREAD_MS
    });
    if !(fresh && different) {
        return false;
    }
    let resets = (!resets.is_empty()).then_some(resets);
    limits.push(LimitReading {
        at: reading.received_at,
        windows,
        resets,
    });
    true
}

fn evict_oldest_costs(costs: &mut BTreeMap<String, SessionCost>) {
    if costs.len() <= MAX_COST_ENTRIES {
        return;
    }
    let mut by_age: Vec<(i64, String)> = costs
        .iter()
        .map(|(id, cost)| (cost.at, id.clone()))
        .collect();
    by_age.sort_by_key(|(at, _)| *at);
    for (_, id) in by_age.iter().take(costs.len() - MAX_COST_ENTRIES) {
        costs.remove(id);
    }
}
