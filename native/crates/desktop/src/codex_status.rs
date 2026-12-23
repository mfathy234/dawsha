//! A Codex session's model and context use, read from the end of its rollout the way the released app reads them.

use dawsha_agents::codex;
use dawsha_agents::scan::{list_files, read_range};
use dawsha_status::{ModelFamily, StatusInfo};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const TAIL_BYTES: u64 = 256 * 1024;
/// How deep the Codex sessions folder is searched (`sessions/YYYY/MM/DD`).
const DEPTH: u32 = 3;

/// Readings kept while a rollout has not changed.
pub type CodexCache = HashMap<PathBuf, (u64, SystemTime, StatusInfo)>;

/// The newest model, the share of the context window in use, its size and the tokens in it.
pub fn info_from_tail(tail: &str) -> (Option<String>, Option<f64>, Option<u64>, Option<u64>) {
    let mut model = None;
    let mut percent = None;
    let mut size = None;
    let mut tokens = None;
    for record in tail
        .lines()
        .filter(|line| line.contains("turn_context") || line.contains("token_count"))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
    {
        let Some(payload) = record.get("payload") else {
            continue;
        };
        if record.get("type").and_then(Value::as_str) == Some("turn_context") {
            if let Some(name) = payload.get("model").and_then(Value::as_str) {
                model = Some(name.to_owned());
            }
        } else if payload.get("type").and_then(Value::as_str) == Some("token_count") {
            let info = payload.get("info");
            let used = info
                .and_then(|info| info.pointer("/last_token_usage/total_tokens"))
                .and_then(Value::as_f64);
            let window = info
                .and_then(|info| info.get("model_context_window"))
                .or_else(|| payload.get("model_context_window"))
                .and_then(Value::as_f64)
                .filter(|window| *window > 0.0);
            tokens = used.map(|used| used as u64).or(tokens);
            if let (Some(used), Some(window)) = (used, window) {
                percent = Some((used / window * 100.0).round().min(100.0));
                size = Some(window as u64);
            }
        }
    }
    (model, percent, size, tokens)
}

/// The readings of the Codex sessions `ids` under `home`.
pub fn read(home: &Path, ids: &[String], cache: &mut CodexCache) -> Vec<StatusInfo> {
    if ids.is_empty() || !dawsha_core::local_path::is_local(home) {
        return Vec::new();
    }
    list_files(&home.join("sessions"), DEPTH, |name| {
        codex::rollout_id(name).is_some_and(|id| ids.contains(&id))
    })
    .into_iter()
    .filter_map(|(path, modified, size)| {
        if let Some((known_size, known_time, info)) = cache.get(&path) {
            if *known_size == size && *known_time == modified {
                return Some(info.clone());
            }
        }
        let id = codex::rollout_id(path.file_name()?.to_str()?)?;
        let tail = read_range(&path, size.saturating_sub(TAIL_BYTES), TAIL_BYTES).ok()?;
        let (model, context_percent, context_window, context_tokens) = info_from_tail(&tail);
        let received_at = modified
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_millis()).ok())?;
        let info = StatusInfo {
            session_id: id,
            model_id: model.clone(),
            model_name: model,
            family: ModelFamily::Codex,
            cwd: None,
            cost_usd: None,
            context_percent,
            context_window,
            context_tokens,
            rate_limits: Vec::new(),
            received_at,
        };
        cache.insert(path, (size, modified, info.clone()));
        Some(info)
    })
    .collect()
}
