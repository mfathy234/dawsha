//! Usage limit warnings: when a 5-hour or weekly window crosses 80% or 95%, and how the warning is delivered.

use crate::limit_messages::{desktop_warning_text, warning_detail, warning_title};
use serde_json::Value;
use std::collections::BTreeMap;

/// A reset whose time moved by more than this is a new window; a jitter of seconds is not.
pub const RESET_JUMP_MS: i64 = 10 * 60_000;
/// Usage at or above this percentage warns.
pub const WARN_AT: f64 = 80.0;
/// Usage at or above this percentage warns again.
pub const DANGER_AT: f64 = 95.0;
/// Readings older than this are stale and never warn.
pub const LIMITS_STALE_MS: i64 = 30 * 60_000;
/// How often the monitor looks at the limits.
pub const CHECK_INTERVAL_MS: u64 = 5_000;
/// Title of a desktop limit warning.
pub const DESKTOP_TITLE: &str = "Dawsha";

/// One usage window reported by an agent.
#[derive(Clone, Debug, PartialEq)]
pub struct RateLimitWindow {
    /// Window key: `five_hour` or `seven_day` are the ones that warn.
    pub key: String,
    pub label: String,
    pub percent: f64,
    /// Reset time in Unix milliseconds, when the agent reports one.
    pub resets_at: Option<i64>,
    /// Model family for per-model weekly windows, such as "opus".
    pub family: Option<String>,
}

/// The windows an agent reported, and when they were read.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentLimitEntry {
    /// Unix milliseconds of the reading.
    pub at: i64,
    pub windows: Vec<RateLimitWindow>,
}

/// The latest known readings for the two agents that report limits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgentLimitStore {
    pub claude: Option<AgentLimitEntry>,
    pub codex: Option<AgentLimitEntry>,
}

/// A window as it is checked now.
#[derive(Clone, Debug, PartialEq)]
pub struct LimitReading {
    pub agent: String,
    pub window: RateLimitWindow,
    /// Stale data, or a window that has already reset, never warns and never changes what is remembered.
    pub stale: bool,
}

/// The highest threshold delivered for one window and the reset it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarnedWindow {
    pub resets_at: Option<i64>,
    /// 80 or 95.
    pub threshold: u8,
}

/// Warned windows keyed by `agent:key`, so the state can be saved as one object.
pub type WarnedWindows = BTreeMap<String, WarnedWindow>;

/// The warned state after a check, and the readings that must be announced.
#[derive(Clone, Debug, PartialEq)]
pub struct WarningResult {
    pub warned: WarnedWindows,
    pub fire: Vec<LimitReading>,
}

/// The `agent:key` id of a window.
pub fn window_id(agent: &str, window: &RateLimitWindow) -> String {
    format!("{agent}:{}", window.key)
}

fn is_tracked(reading: &LimitReading) -> bool {
    matches!(reading.agent.as_str(), "claude" | "codex")
        && matches!(reading.window.key.as_str(), "five_hour" | "seven_day")
        && reading.window.percent.is_finite()
}

fn threshold_for(percent: f64) -> Option<u8> {
    if percent >= DANGER_AT {
        Some(95)
    } else if percent >= WARN_AT {
        Some(80)
    } else {
        None
    }
}

fn same_window(known: Option<i64>, resets_at: Option<i64>) -> bool {
    match (known, resets_at) {
        (Some(known), Some(resets_at)) => resets_at.saturating_sub(known) <= RESET_JUMP_MS,
        _ => true,
    }
}

/// Warns at 80% and again at 95%, once per window until it resets or usage falls back under 80%.
/// A jump across both thresholds gives one notice at the current percentage and remembers both.
pub fn detect_limit_warnings(previous: &WarnedWindows, readings: &[LimitReading]) -> WarningResult {
    let mut warned = previous.clone();
    let mut fire = Vec::new();
    for reading in readings {
        if reading.stale || !is_tracked(reading) {
            continue;
        }
        let id = window_id(&reading.agent, &reading.window);
        let known = warned.get(&id).cloned();
        let Some(threshold) = threshold_for(reading.window.percent) else {
            if known.is_some() {
                warned.remove(&id);
            }
            continue;
        };
        let same = known.filter(|known| same_window(known.resets_at, reading.window.resets_at));
        if let Some(known) = &same {
            if known.threshold >= threshold {
                if known.resets_at.is_none() && reading.window.resets_at.is_some() {
                    warned.insert(
                        id,
                        WarnedWindow {
                            resets_at: reading.window.resets_at,
                            threshold: known.threshold,
                        },
                    );
                }
                continue;
            }
        }
        let resets_at = reading
            .window
            .resets_at
            .or_else(|| same.as_ref().and_then(|known| known.resets_at));
        fire.push(reading.clone());
        warned.insert(
            id,
            WarnedWindow {
                resets_at,
                threshold,
            },
        );
    }
    WarningResult { warned, fire }
}

/// Keeps only well-formed saved dedupe entries for the two tracked agents and windows.
pub fn sanitize_warned_windows(value: &Value) -> WarnedWindows {
    let Some(raw) = value.as_object() else {
        return BTreeMap::new();
    };
    let mut clean = BTreeMap::new();
    for agent in ["claude", "codex"] {
        for key in ["five_hour", "seven_day"] {
            let id = format!("{agent}:{key}");
            let Some(entry) = raw.get(&id).and_then(Value::as_object) else {
                continue;
            };
            let resets_at = match entry.get("resetsAt") {
                Some(Value::Null) => None,
                Some(value) => match value.as_i64().filter(|ms| *ms > 0) {
                    Some(ms) => Some(ms),
                    None => continue,
                },
                None => continue,
            };
            let threshold = match entry.get("threshold").map(Value::as_i64) {
                None => 80,
                Some(Some(95)) => 95,
                Some(Some(80)) => 80,
                Some(_) => continue,
            };
            clean.insert(
                id,
                WarnedWindow {
                    resets_at,
                    threshold,
                },
            );
        }
    }
    clean
}

/// A reading is stale when its reading is old, or when every window with a reset time has already reset.
pub fn limits_stale(entry: &AgentLimitEntry, now: i64) -> bool {
    if now.saturating_sub(entry.at) > LIMITS_STALE_MS {
        return true;
    }
    let resets: Vec<i64> = entry.windows.iter().filter_map(|w| w.resets_at).collect();
    !resets.is_empty() && resets.iter().all(|resets_at| *resets_at <= now)
}

/// Every window of the stored readings, Claude first, each marked stale when it can no longer be trusted.
pub fn limit_readings(store: &AgentLimitStore, now: i64) -> Vec<LimitReading> {
    [("claude", &store.claude), ("codex", &store.codex)]
        .into_iter()
        .filter_map(|(agent, entry)| entry.as_ref().map(|entry| (agent, entry)))
        .flat_map(|(agent, entry)| {
            let stale = limits_stale(entry, now);
            entry.windows.iter().map(move |window| LimitReading {
                agent: agent.to_owned(),
                window: window.clone(),
                stale: stale || window.resets_at.is_some_and(|resets_at| resets_at <= now),
            })
        })
        .collect()
}

/// The newest non-empty reading. On a tie the first one wins, as a stable sort would give.
pub fn newest_limits(candidates: Vec<AgentLimitEntry>) -> Option<AgentLimitEntry> {
    candidates
        .into_iter()
        .filter(|entry| !entry.windows.is_empty())
        .reduce(|best, entry| if entry.at > best.at { entry } else { best })
}

/// Claude's readings: the live status line wins unless the saved history is newer.
pub fn select_claude_limits(
    latest: Option<AgentLimitEntry>,
    saved: Option<AgentLimitEntry>,
) -> Option<AgentLimitEntry> {
    match latest {
        Some(latest) if saved.as_ref().is_none_or(|saved| latest.at >= saved.at) => Some(latest),
        _ => saved,
    }
}

/// The user's notification preferences for limit warnings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitWarningSettings {
    pub warn_usage_limits: bool,
    /// Whether desktop notifications are on at all.
    pub notifications: bool,
    pub sound: bool,
}

/// A warning on its way to the user: an in-app line, or a desktop notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LimitDelivery {
    Toast(String),
    Desktop {
        title: String,
        body: String,
        sound: bool,
    },
}

/// What a check changed: the state to save first, then the deliveries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitWarningPlan {
    pub warned: WarnedWindows,
    pub deliveries: Vec<LimitDelivery>,
}

/// Decides what one limit check does. None means nothing changed or warnings are off.
/// Each warning goes one way: the in-app line when notifications are off or the window is in front, otherwise the desktop.
pub fn plan_limit_warnings(
    settings: &LimitWarningSettings,
    previous: &WarnedWindows,
    readings: &[LimitReading],
    window_focused: bool,
    now: i64,
) -> Option<LimitWarningPlan> {
    if !settings.warn_usage_limits {
        return None;
    }
    let result = detect_limit_warnings(previous, readings);
    if result.warned == *previous {
        return None;
    }
    let deliveries = result
        .fire
        .iter()
        .map(|reading| deliver(settings, window_focused, reading, now))
        .collect();
    Some(LimitWarningPlan {
        warned: result.warned,
        deliveries,
    })
}

fn deliver(
    settings: &LimitWarningSettings,
    window_focused: bool,
    reading: &LimitReading,
    now: i64,
) -> LimitDelivery {
    let name = agent_display_name(&reading.agent);
    if !settings.notifications || window_focused {
        let message = format!(
            "{}. {}",
            warning_title(name, &reading.window),
            warning_detail(&reading.window, now)
        );
        return LimitDelivery::Toast(message);
    }
    LimitDelivery::Desktop {
        title: DESKTOP_TITLE.into(),
        body: desktop_warning_text(name, &reading.window),
        sound: settings.sound,
    }
}

fn agent_display_name(agent: &str) -> &str {
    match agent {
        "claude" => "Claude",
        "codex" => "Codex",
        other => other,
    }
}
