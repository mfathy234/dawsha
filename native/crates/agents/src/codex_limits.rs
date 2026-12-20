//! Codex's account limits: the newest rate-limit reading in its rollout files, read the way the Electron app reads them.

use crate::codex::rollout_id;
use crate::scan::{list_files, read_range};
use dawsha_accounts::{LimitEntry, LimitWindow};
use serde_json::{Map, Value};
use std::cmp::Reverse;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// How much of a rollout's end is read; the newest limit line sits there.
const TAIL_BYTES: u64 = 256 * 1024;
/// How many of the newest rollout files are searched.
const FILES_TRIED: usize = 4;
/// How deep under `sessions` rollout files are looked for.
const SESSION_DEPTH: u32 = 3;
/// The window lengths Codex names, in minutes.
const FIVE_HOURS: i64 = 300;
const ONE_WEEK: i64 = 10_080;
const ONE_DAY: i64 = 1_440;
const ONE_HOUR: i64 = 60;

/// The windows of one token-count line and when it was written, in Unix milliseconds; `at` is None when the line has no timestamp.
#[derive(Clone, Debug, PartialEq)]
pub struct CodexReading {
    pub at: Option<i64>,
    pub windows: Vec<LimitWindow>,
}

/// The newest token_count line that carries at least one window; the newest lines often report both windows as null.
pub fn parse_codex_limits(text: &str) -> Option<CodexReading> {
    text.lines().rev().find_map(|line| {
        if !line.contains("rate_limits") {
            return None;
        }
        let raw: Value = serde_json::from_str(line).ok()?;
        if raw.get("type")?.as_str()? != "event_msg" {
            return None;
        }
        let payload = raw.get("payload")?.as_object()?;
        if payload.get("type")?.as_str()? != "token_count" {
            return None;
        }
        let limits = payload.get("rate_limits")?.as_object()?;
        let windows = windows_of(limits);
        if windows.is_empty() {
            return None;
        }
        let at = raw
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
            .map(|stamp| stamp.timestamp_millis());
        Some(CodexReading { at, windows })
    })
}

fn windows_of(limits: &Map<String, Value>) -> Vec<LimitWindow> {
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|slot| parse_window(limits.get(slot)?, slot))
        .collect()
}

fn parse_window(value: &Value, slot: &str) -> Option<LimitWindow> {
    let object = value.as_object()?;
    let percent = object.get("used_percent")?.as_f64()?;
    if !percent.is_finite() {
        return None;
    }
    let minutes = object.get("window_minutes").and_then(Value::as_f64);
    let resets = object.get("resets_at").and_then(Value::as_f64);
    let (key, label) = window_name(minutes, slot);
    Some(LimitWindow {
        key,
        label,
        percent: percent.clamp(0.0, 100.0),
        resets_at: resets.map(|seconds| (seconds * 1000.0).round() as i64),
    })
}

/// The key and label of a window from its length: 5 hours and a week are named; other lengths are named from their minutes.
fn window_name(minutes: Option<f64>, slot: &str) -> (String, String) {
    let whole = minutes.filter(|m| m.is_finite() && m.fract() == 0.0 && *m > 0.0);
    let Some(minutes) = whole.map(|m| m as i64) else {
        return (slot.to_string(), "limit".to_string());
    };
    match minutes {
        FIVE_HOURS => ("five_hour".to_string(), "5h".to_string()),
        ONE_WEEK => ("seven_day".to_string(), "week".to_string()),
        _ => {
            let label = if minutes % ONE_DAY == 0 {
                format!("{}d", minutes / ONE_DAY)
            } else if minutes % ONE_HOUR == 0 {
                format!("{}h", minutes / ONE_HOUR)
            } else {
                format!("{minutes}m")
            };
            (format!("window_{minutes}m"), label)
        }
    }
}

/// The newest limit reading among the newest rollout files under `home/sessions`; None when no file has one.
pub fn read_codex_limits(home: &Path) -> Option<LimitEntry> {
    let mut files = list_files(&home.join("sessions"), SESSION_DEPTH, |name| {
        rollout_id(name).is_some()
    });
    files.sort_by_key(|(_, modified, _)| Reverse(*modified));
    files
        .into_iter()
        .take(FILES_TRIED)
        .find_map(|(path, modified, size)| {
            let text = read_range(&path, size.saturating_sub(TAIL_BYTES), TAIL_BYTES).ok()?;
            let reading = parse_codex_limits(&text)?;
            Some(LimitEntry {
                at: reading.at.unwrap_or_else(|| unix_millis(modified)),
                windows: reading.windows,
            })
        })
}

fn unix_millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}
