//! The model a Claude session last answered with, read from the end of its log, for sessions with no status line.

use dawsha_agents::scan::read_range;
use dawsha_status::{model_family, StatusInfo};
use serde_json::Value;
use std::path::Path;
use std::time::SystemTime;

use crate::codex_status::CodexCache;

const TAIL_BYTES: u64 = 256 * 1024;

/// The model of the last real reply in `tail`; the program's own notes name "<synthetic>".
pub fn model_in(tail: &str) -> Option<String> {
    tail.lines()
        .rev()
        .filter(|line| line.contains("\"assistant\"") && line.contains("\"model\""))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|record| record.get("isSidechain").and_then(Value::as_bool) != Some(true))
        .find_map(|record| {
            let model = record.pointer("/message/model")?.as_str()?;
            model.starts_with("claude-").then(|| model.to_owned())
        })
}

/// "claude-opus-5-6" reads as "Opus 5.6"; a date at its end is left out.
pub fn readable(id: &str) -> String {
    let mut name = String::new();
    let mut numbers: Vec<&str> = Vec::new();
    for part in id.trim_start_matches("claude-").split('-') {
        if part.bytes().all(|byte| byte.is_ascii_digit()) {
            if part.len() < 6 {
                numbers.push(part);
            }
        } else if name.is_empty() {
            let mut letters = part.chars();
            name = letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(letters).collect()
            });
        }
    }
    if numbers.is_empty() {
        name
    } else {
        format!("{name} {}", numbers.join("."))
    }
}

/// The readings of the Claude sessions `ids`, whose logs are in the folders of `projects`.
pub fn read(projects: &Path, ids: &[String], cache: &mut CodexCache) -> Vec<StatusInfo> {
    if ids.is_empty() || !dawsha_core::local_path::is_local(projects) {
        return Vec::new();
    }
    let folders: Vec<_> = std::fs::read_dir(projects)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect();
    ids.iter()
        .filter(|id| {
            id.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
        .filter_map(|id| {
            let name = format!("{id}.jsonl");
            let known = cache.keys().find(|path| path.ends_with(&name)).cloned();
            let path = known.or_else(|| {
                let mut paths = folders.iter().map(|folder| folder.join(&name));
                paths.find(|path| path.is_file())
            })?;
            let data = std::fs::metadata(&path).ok()?;
            let (size, modified) = (data.len(), data.modified().ok()?);
            if let Some((known_size, known_time, info)) = cache.get(&path) {
                if *known_size == size && *known_time == modified {
                    return Some(info.clone());
                }
            }
            let tail = read_range(&path, size.saturating_sub(TAIL_BYTES), TAIL_BYTES).ok()?;
            let model = model_in(&tail)?;
            let since = modified.duration_since(SystemTime::UNIX_EPOCH).ok()?;
            let info = StatusInfo {
                session_id: id.clone(),
                family: model_family(Some(&model)),
                model_name: Some(readable(&model)),
                model_id: Some(model),
                cwd: None,
                cost_usd: None,
                context_percent: None,
                context_window: None,
                context_tokens: None,
                rate_limits: Vec::new(),
                received_at: i64::try_from(since.as_millis()).ok()?,
            };
            cache.insert(path, (size, modified, info.clone()));
            Some(info)
        })
        .collect()
}
