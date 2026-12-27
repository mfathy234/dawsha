//! Status payload, session attention, and agent hook bridge behavior.

pub mod activity;
pub mod prompt;
pub mod rules;

use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const BRIDGE_SCRIPT_NAME: &str = "statusline-bridge.js";
const BRIDGE_CONFIG_NAME: &str = "bridge-config.json";
const STATE_NAME: &str = "bridge-state.json";
const BACKUP_SUFFIX: &str = ".dawsha-backup";

/// Model family inferred from a model identifier or display name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelFamily {
    Opus,
    Sonnet,
    Haiku,
    Fable,
    Codex,
    Other,
}

/// One usage limit window from an agent status payload.
#[derive(Clone, Debug, PartialEq)]
pub struct RateLimitWindow {
    pub key: String,
    pub label: String,
    pub percent: f64,
    pub resets_at: Option<f64>,
    pub family: Option<ModelFamily>,
}

/// Parsed status information for one agent session.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusInfo {
    pub session_id: String,
    pub model_id: Option<String>,
    pub model_name: Option<String>,
    pub family: ModelFamily,
    pub cwd: Option<String>,
    pub cost_usd: Option<f64>,
    pub context_percent: Option<f64>,
    /// The model's context window in tokens, when the agent says it.
    pub context_window: Option<u64>,
    /// The tokens in the context, when the log says it.
    pub context_tokens: Option<u64>,
    pub rate_limits: Vec<RateLimitWindow>,
    pub received_at: i64,
}

fn string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}
fn number(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64).filter(|n| n.is_finite())
}

/// Infers a model family using the Dawsha 1 status-line matching rules.
pub fn model_family(text: Option<&str>) -> ModelFamily {
    let value = text.unwrap_or_default().to_lowercase();
    if value.contains("opus") {
        ModelFamily::Opus
    } else if value.contains("sonnet") {
        ModelFamily::Sonnet
    } else if value.contains("haiku") {
        ModelFamily::Haiku
    } else if value.contains("fable") {
        ModelFamily::Fable
    } else if value.contains("gpt")
        || value.contains("codex")
        || (1..=9).any(|n| value.contains(&format!("o{n}")))
    {
        ModelFamily::Codex
    } else {
        ModelFamily::Other
    }
}

fn label(key: &str) -> String {
    if key == "five_hour" {
        return "5h".into();
    }
    if key == "seven_day" {
        return "week".into();
    }
    let mut value = key
        .strip_prefix("five_hour")
        .map(|s| format!("5h{}", s))
        .or_else(|| key.strip_prefix("seven_day").map(|s| format!("week{}", s)))
        .unwrap_or_else(|| key.to_owned());
    value = value.replace('_', " ").trim().to_owned();
    value
}

/// Converts seconds-since-epoch values to milliseconds when needed.
pub fn to_millis(epoch: f64) -> f64 {
    if epoch < 100_000_000_000.0 {
        epoch * 1000.0
    } else {
        epoch
    }
}

/// Parses one status-line JSON payload, returning `None` for malformed or unidentified sessions.
pub fn parse_status_payload(text: &str, received_at: i64) -> Option<StatusInfo> {
    let raw: Value = serde_json::from_str(text).ok()?;
    let object = raw.as_object()?;
    let session_id = string(object.get("session_id"))?;
    let model = object.get("model").and_then(Value::as_object);
    let model_id = model.and_then(|m| string(m.get("id")));
    let display = model.and_then(|m| string(m.get("display_name")));
    let model_name = display
        .as_ref()
        .map(|s| {
            let mut depth = 0_u32;
            let mut out = String::new();
            for c in s.chars() {
                if c == '(' {
                    depth += 1;
                } else if c == ')' && depth > 0 {
                    depth -= 1;
                } else if depth == 0 {
                    out.push(c);
                }
            }
            out.split_whitespace().collect::<Vec<_>>().join(" ")
        })
        .filter(|s| !s.is_empty())
        .or_else(|| model_id.clone());
    let family = model_family(model_id.as_deref().or(display.as_deref()));
    let cost = object
        .get("cost")
        .and_then(Value::as_object)
        .and_then(|v| number(v.get("total_cost_usd")));
    let context = object
        .get("context_window")
        .and_then(Value::as_object)
        .and_then(|v| number(v.get("used_percentage")))
        .map(|v| v.clamp(0.0, 100.0));
    let context_window = object
        .get("context_window")
        .and_then(|v| v.get("context_window_size"))
        .and_then(Value::as_u64)
        .filter(|size| *size > 0);
    let mut rate_limits = Vec::new();
    if let Some(limits) = object.get("rate_limits").and_then(Value::as_object) {
        for (key, value) in limits {
            if let Some(entry) = value.as_object() {
                if let Some(percent) = number(entry.get("used_percentage")) {
                    let f = model_family(Some(key));
                    let family = matches!(
                        f,
                        ModelFamily::Opus
                            | ModelFamily::Sonnet
                            | ModelFamily::Haiku
                            | ModelFamily::Fable
                    )
                    .then_some(f);
                    rate_limits.push(RateLimitWindow {
                        key: key.clone(),
                        label: label(key),
                        percent: percent.clamp(0.0, 100.0),
                        resets_at: number(entry.get("resets_at")).map(to_millis),
                        family,
                    });
                }
            }
        }
    }
    rate_limits.sort_by_key(|w| {
        if w.key == "five_hour" {
            0
        } else if w.key == "seven_day" {
            1
        } else {
            2
        }
    });
    Some(StatusInfo {
        session_id,
        model_id,
        model_name,
        family,
        cwd: string(object.get("cwd")),
        cost_usd: cost,
        context_percent: context,
        context_window,
        context_tokens: None,
        rate_limits,
        received_at,
    })
}

/// A cache entry keyed by the file's modified time.
#[derive(Clone, Debug)]
pub struct CachedStatus {
    pub modified: SystemTime,
    pub info: Option<StatusInfo>,
}

/// Reads valid JSON status files, removes files older than seven days, and reuses unchanged parses.
pub fn read_status_dir(
    dir: &Path,
    cache: &mut HashMap<PathBuf, CachedStatus>,
    now: SystemTime,
) -> Vec<StatusInfo> {
    let entries = match fs::read_dir(dir) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let mut infos = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|v| v.to_str()) != Some("json") {
            continue;
        }
        let modified = match entry.metadata().and_then(|m| m.modified()) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if now.duration_since(modified).unwrap_or_default() > KEEP {
            let _ = fs::remove_file(&path);
            cache.remove(&path);
            continue;
        }
        let cached = cache.get(&path).filter(|v| v.modified == modified).cloned();
        let item = match cached {
            Some(v) => v,
            None => {
                let info = fs::read_to_string(&path).ok().and_then(|s| {
                    parse_status_payload(
                        &s,
                        modified
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis()
                            .min(i64::MAX as u128) as i64,
                    )
                });
                let v = CachedStatus { modified, info };
                cache.insert(path, v.clone());
                v
            }
        };
        if let Some(info) = item.info {
            infos.push(info);
        }
    }
    infos
}

/// Session attention state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attention {
    None,
    Done,
    Needs,
}
/// Observed process state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservedStatus {
    Busy,
    Idle,
    Exited,
}
/// Stored state used by the attention transition function.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttentionMemory {
    pub status: Option<ObservedStatus>,
    pub attention: Attention,
    pub waiting_at: Option<i64>,
    pub notified_at: Option<i64>,
}
/// Inputs for one attention transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttentionObservation {
    pub status: ObservedStatus,
    pub waiting: bool,
    pub focused: bool,
    pub visible: bool,
    pub window_focused: bool,
    pub now: Option<i64>,
}
/// Result from one attention transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttentionStep {
    pub memory: AttentionMemory,
    pub notify: Option<Attention>,
}
/// Returns the initial attention memory.
pub fn initial_attention() -> AttentionMemory {
    AttentionMemory {
        status: None,
        attention: Attention::None,
        waiting_at: None,
        notified_at: None,
    }
}

/// Applies the Dawsha 1 grace, focus, completion, and notification cooldown rules.
pub fn step_attention(memory: AttentionMemory, obs: AttentionObservation) -> AttentionStep {
    let watching = obs.focused && obs.window_focused;
    let needs = obs.waiting && obs.status != ObservedStatus::Exited;
    let finished =
        memory.status == Some(ObservedStatus::Busy) && obs.status == ObservedStatus::Idle;
    let within = memory.attention == Attention::Needs
        && obs
            .now
            .zip(memory.waiting_at)
            .is_some_and(|(n, at)| n - at < 10_000);
    let cooling = obs
        .now
        .zip(memory.notified_at)
        .is_some_and(|(n, at)| n - at < 120_000);
    let mut attention = Attention::None;
    let mut event = None;
    if obs.status != ObservedStatus::Exited && !watching {
        if needs || within {
            attention = Attention::Needs;
            if memory.attention != Attention::Needs && !cooling {
                event = Some(Attention::Needs);
            }
        } else if memory.attention == Attention::Done && obs.status == ObservedStatus::Idle {
            attention = Attention::Done;
        } else if finished {
            attention = Attention::Done;
            event = Some(Attention::Done);
        }
    }
    let notify = event.filter(|_| !obs.window_focused || !obs.visible);
    let notified_at = if watching {
        None
    } else if notify == Some(Attention::Needs) {
        obs.now
    } else {
        memory.notified_at
    };
    AttentionStep {
        memory: AttentionMemory {
            status: Some(obs.status),
            attention,
            waiting_at: if watching {
                None
            } else if needs {
                obs.now
            } else {
                memory.waiting_at
            },
            notified_at,
        },
        notify,
    }
}

/// Returns waiting session IDs, excluding exited sessions and preserving input order.
pub fn waiting_session_ids(sessions: &[(String, bool, bool, String)]) -> Vec<String> {
    sessions
        .iter()
        .filter(|(_, exited, waiting, attention)| !exited && (*waiting || attention == "needs"))
        .map(|(id, _, _, _)| id.clone())
        .collect()
}
/// Returns current IDs that were absent from the prior list, once each.
pub fn newly_waiting(previous: &[String], current: &[String]) -> Vec<String> {
    let known: HashSet<&str> = previous.iter().map(String::as_str).collect();
    let mut seen = HashSet::new();
    current
        .iter()
        .filter(|id| !known.contains(id.as_str()) && seen.insert(id.as_str()))
        .cloned()
        .collect()
}

/// UI session states shown in tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Needs,
    Working,
    Done,
    Idle,
    Exited,
}
/// Text and subdued style for a session tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabStatus {
    pub text: String,
    pub quiet: bool,
}
/// Maps session state to its tab label, using an age for unselected idle sessions.
pub fn tab_status(state: SessionState, since: i64, now: i64, selected: bool) -> TabStatus {
    let text = match state {
        SessionState::Needs => "Needs you".to_owned(),
        SessionState::Working => "Working".to_owned(),
        SessionState::Done => "Done".to_owned(),
        SessionState::Exited => "Exited".to_owned(),
        SessionState::Idle => {
            if selected {
                return TabStatus {
                    text: String::new(),
                    quiet: true,
                };
            }
            let ms = (now - since).max(0);
            let min = ms / 60_000;
            if min < 1 {
                String::new()
            } else if min < 60 {
                format!("{min}m")
            } else if min / 60 < 48 {
                format!("{}h", min / 60)
            } else {
                format!("{}d", min / 1440)
            }
        }
    };
    TabStatus {
        text,
        quiet: state == SessionState::Idle,
    }
}
/// Returns whether an unread completed session uses a strong tab title.
pub fn tab_name_strong(state: SessionState, unread: bool) -> bool {
    state == SessionState::Done && unread
}

/// Locations used by the status bridge.
#[derive(Clone, Debug)]
pub struct BridgeLocations {
    pub settings_path: PathBuf,
    pub bin_dir: PathBuf,
    pub status_dir: PathBuf,
    pub node_path: Option<PathBuf>,
}
/// Bridge preview before installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgePreview {
    pub settings_path: PathBuf,
    pub previous_command: Option<String>,
    pub error: Option<String>,
}
/// Bridge installation status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeStatus {
    pub installed: bool,
    pub settings_path: PathBuf,
    pub error: Option<String>,
}
/// Bridge operation result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BridgeResult {
    Ok { note: Option<String> },
    Err { error: String },
}
fn bridge_command(where_: &BridgeLocations) -> String {
    format!(
        "node \"{}\"",
        where_
            .bin_dir
            .join(BRIDGE_SCRIPT_NAME)
            .to_string_lossy()
            .replace('\\', "/")
    )
}
fn object(value: &Value) -> Option<&Map<String, Value>> {
    value.as_object()
}
fn settings(path: &Path) -> Result<(Map<String, Value>, String, bool), String> {
    if !path.exists() {
        return Ok((Map::new(), "  ".into(), false));
    }
    let text = fs::read_to_string(path)
        .map_err(|e| format!("{} could not be read: {e}", path.display()))?;
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{} could not be parsed as JSON: {e}", path.display()))?;
    let data = object(&value)
        .cloned()
        .ok_or_else(|| format!("{} is not a JSON object.", path.display()))?;
    let indent = text
        .lines()
        .find_map(|l| {
            let trimmed = l.trim_start();
            if trimmed.starts_with('"') && l.len() > trimmed.len() {
                Some(
                    l.chars()
                        .take(l.chars().count() - trimmed.chars().count())
                        .collect(),
                )
            } else {
                None
            }
        })
        .unwrap_or_else(|| "  ".into());
    Ok((data, indent, true))
}
fn atomic_json(path: &Path, value: &Value, indent: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut bytes = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    let mut writer = serde_json::Serializer::with_formatter(&mut bytes, formatter);
    serde::Serialize::serialize(value, &mut writer).map_err(|e| e.to_string())?;
    let mut text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    text.push('\n');
    let temp = PathBuf::from(format!("{}.tmp", path.display()));
    fs::write(&temp, text).map_err(|e| e.to_string())?;
    fs::rename(&temp, path).map_err(|e| e.to_string())
}
fn previous(value: Option<&Value>) -> Option<String> {
    value
        .and_then(|v| v.get("command"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}
fn is_ours(value: Option<&Value>, where_: &BridgeLocations) -> bool {
    previous(value).as_deref() == Some(bridge_command(where_).as_str())
}

/// Previews the current status command without changing files.
pub fn bridge_preview(where_: &BridgeLocations) -> BridgePreview {
    match settings(&where_.settings_path) {
        Ok((data, _, _)) => {
            let current = data.get("statusLine");
            BridgePreview {
                settings_path: where_.settings_path.clone(),
                previous_command: if is_ours(current, where_) {
                    None
                } else {
                    previous(current)
                },
                error: None,
            }
        }
        Err(e) => BridgePreview {
            settings_path: where_.settings_path.clone(),
            previous_command: None,
            error: Some(e),
        },
    }
}
/// Reports whether the bridge command is installed.
pub fn bridge_status(where_: &BridgeLocations) -> BridgeStatus {
    match settings(&where_.settings_path) {
        Ok((data, _, _)) => BridgeStatus {
            installed: is_ours(data.get("statusLine"), where_),
            settings_path: where_.settings_path.clone(),
            error: None,
        },
        Err(e) => BridgeStatus {
            installed: false,
            settings_path: where_.settings_path.clone(),
            error: Some(e),
        },
    }
}
/// Brings an installed script up to this version's: 2.0.0 to 2.0.6 installed one that was cut short.
pub fn refresh_bridge(where_: &BridgeLocations) {
    let script = where_.bin_dir.join(BRIDGE_SCRIPT_NAME);
    let old = fs::read(&script).is_ok_and(|held| held != BRIDGE_SCRIPT.as_bytes());
    if old && bridge_status(where_).installed {
        let _ = fs::write(script, BRIDGE_SCRIPT);
    }
}
/// Installs the status script and settings command, preserving prior settings and backup behavior.
pub fn install_bridge(where_: &BridgeLocations) -> BridgeResult {
    if where_.node_path.is_none() {
        return BridgeResult::Err {
            error: "Node.js was not found on PATH. The status-line script needs it to run.".into(),
        };
    }
    let (mut data, indent, existed) = match settings(&where_.settings_path) {
        Ok(v) => v,
        Err(e) => return BridgeResult::Err { error: e },
    };
    let current = data.get("statusLine").cloned();
    if is_ours(current.as_ref(), where_) {
        return BridgeResult::Ok {
            note: Some("Already installed.".into()),
        };
    }
    let command = bridge_command(where_);
    let old_command = previous(current.as_ref());
    let result = (|| -> Result<(), String> {
        fs::create_dir_all(&where_.bin_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&where_.status_dir).map_err(|e| e.to_string())?;
        fs::write(where_.bin_dir.join(BRIDGE_SCRIPT_NAME), BRIDGE_SCRIPT)
            .map_err(|e| e.to_string())?;
        fs::write(
            where_.bin_dir.join(BRIDGE_CONFIG_NAME),
            serde_json::to_vec_pretty(
                &serde_json::json!({"statusDir":where_.status_dir,"previousCommand":old_command}),
            )
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let state = serde_json::json!({"command":command,"previous":current});
        fs::write(
            where_.bin_dir.join(STATE_NAME),
            serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        if existed {
            fs::copy(
                &where_.settings_path,
                PathBuf::from(format!(
                    "{}{}",
                    where_.settings_path.display(),
                    BACKUP_SUFFIX
                )),
            )
            .map_err(|e| e.to_string())?;
        }
        let mut line = current
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        line.insert("type".into(), Value::String("command".into()));
        line.insert("command".into(), Value::String(command));
        data.insert("statusLine".into(), Value::Object(line));
        atomic_json(&where_.settings_path, &Value::Object(data), &indent)
    })();
    match result {
        Ok(()) => BridgeResult::Ok { note: None },
        Err(e) => BridgeResult::Err {
            error: format!("Could not edit {}: {e}", where_.settings_path.display()),
        },
    }
}
/// Restores the prior status command if the installed command is still present, then removes bridge state.
pub fn uninstall_bridge(where_: &BridgeLocations) -> BridgeResult {
    let (mut data, indent, _) = match settings(&where_.settings_path) {
        Ok(v) => v,
        Err(e) => return BridgeResult::Err { error: e },
    };
    let state_path = where_.bin_dir.join(STATE_NAME);
    let state = fs::read_to_string(&state_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let prior = state
        .as_ref()
        .and_then(|v| v.get("previous"))
        .cloned()
        .unwrap_or(Value::Null);
    let mut note = None;
    let result = (|| -> Result<(), String> {
        if is_ours(data.get("statusLine"), where_) {
            if prior.is_null() {
                data.remove("statusLine");
            } else {
                data.insert("statusLine".into(), prior);
            }
            atomic_json(&where_.settings_path, &Value::Object(data), &indent)?;
        } else if data.contains_key("statusLine") {
            note = Some("The statusLine in settings.json was changed after install, so it was left as it is.".into());
        }
        for name in [STATE_NAME, BRIDGE_CONFIG_NAME] {
            let _ = fs::remove_file(where_.bin_dir.join(name));
        }
        Ok(())
    })();
    match result {
        Ok(()) => BridgeResult::Ok { note },
        Err(e) => BridgeResult::Err {
            error: format!("Could not edit {}: {e}", where_.settings_path.display()),
        },
    }
}

/// The hook script, byte for byte the one Dawsha 1 installs.
pub const BRIDGE_SCRIPT: &str = include_str!("statusline-bridge.js");
