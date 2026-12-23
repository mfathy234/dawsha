//! Reads tracked agent operation snapshots from the Dawsha ops folders.

use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

const MAX_TRACKED: usize = 256;
const MAX_SNAPSHOT_BYTES: u64 = 1_048_576;
static OPS_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedSnapshot>>> = OnceLock::new();

#[derive(Clone)]
struct CachedSnapshot {
    modified: Option<SystemTime>,
    size: u64,
    snapshot: Option<OpsSnapshot>,
}

/// Window state for snapshots belonging to currently tracked agent sessions.
#[derive(Default)]
pub struct OpsState {
    /// Session ids currently reported by Claude panes.
    pub tracked: Vec<String>,
    /// Latest snapshots delivered to the window.
    pub snapshots: Vec<OpsSnapshot>,
    /// A read result error shown on the Home board.
    pub error: Option<String>,
    /// Request generation used to ignore late answers after tracking changes.
    pub generation: u64,
    /// Whether one filesystem read is running.
    pub busy: bool,
    /// Next one second watcher poll.
    pub next: Option<Instant>,
}

/// Poll interval used by Dawsha 1's operations watcher.
pub const POLL_EVERY: Duration = Duration::from_secs(1);

/// A validated session snapshot used by the Home board.
#[derive(Debug, Clone, PartialEq)]
pub struct OpsSnapshot {
    /// Session id the agent wrote into the snapshot.
    pub session_id: String,
    /// Snapshot update time in milliseconds.
    pub updated_at: i64,
    /// Whether the session has ended.
    pub ended: bool,
    /// Model name from the session.
    pub model: Option<String>,
    /// Current plan title and progress, when present.
    pub plan: Option<(Option<String>, f64, f64)>,
    /// Number of currently running agents.
    pub running_agents: usize,
    /// Recent file paths from the snapshot.
    pub files: Vec<String>,
    /// Most recent build or test status.
    pub latest_check: Option<(String, bool, Option<String>)>,
}

/// The OS-specific ops folders, following `DAWSHA_OPS_DIR` when it is set.
pub fn ops_dirs() -> Vec<PathBuf> {
    if let Some(path) = std::env::var_os("DAWSHA_OPS_DIR").filter(|value| !value.is_empty()) {
        return vec![PathBuf::from(path)];
    }
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| {
        home().map(|path| {
            if cfg!(target_os = "windows") {
                path.join("AppData").join("Roaming")
            } else {
                path.join("Library").join("Application Support")
            }
        })
    });
    let Some(roaming) = roaming else {
        return Vec::new();
    };
    vec![
        roaming.join("dawsha").join("ops"),
        roaming.join("claude-grid").join("ops"),
    ]
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("HOME").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
}

/// Reads the newest snapshot for each tracked session from the supplied ops folders.
pub fn list_ops(dirs: &[PathBuf], tracked: &[String]) -> Result<Vec<OpsSnapshot>, String> {
    if tracked.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<&str> = tracked
        .iter()
        .take(MAX_TRACKED)
        .map(String::as_str)
        .collect();
    let mut newest: HashMap<String, OpsSnapshot> = HashMap::new();
    let cache = OPS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cached = cache
        .lock()
        .map_err(|_| "The ops snapshot cache is unavailable.".to_string())?
        .clone();
    let mut seen = std::collections::HashSet::new();
    let mut roots = Vec::new();
    for dir in dirs {
        let Ok(root) = std::fs::canonicalize(dir) else {
            continue;
        };
        let entries = match std::fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => continue,
        };
        roots.push(root.clone());
        for entry in entries {
            let Ok(entry) = entry else { continue };
            if entry.path().extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let path = entry.path();
            let Ok(real) = std::fs::canonicalize(&path) else {
                continue;
            };
            if !real.starts_with(&root) {
                continue;
            }
            seen.insert(real.clone());
            let Ok(metadata) = std::fs::metadata(&real) else {
                continue;
            };
            if !metadata.is_file() || metadata.len() > MAX_SNAPSHOT_BYTES {
                continue;
            }
            let modified = metadata.modified().ok();
            let known = cached.get(&real);
            let snapshot = if known
                .is_some_and(|entry| entry.modified == modified && entry.size == metadata.len())
            {
                known.and_then(|entry| entry.snapshot.clone())
            } else {
                let parsed = std::fs::read_to_string(&real)
                    .ok()
                    .and_then(|text| parse_snapshot(&text));
                let snapshot = parsed.or_else(|| known.and_then(|entry| entry.snapshot.clone()));
                cached.insert(
                    real.clone(),
                    CachedSnapshot {
                        modified,
                        size: metadata.len(),
                        snapshot: snapshot.clone(),
                    },
                );
                snapshot
            };
            let Some(snapshot) = snapshot else { continue };
            if !ids.contains(&snapshot.session_id.as_str()) {
                continue;
            }
            let replace = newest
                .get(&snapshot.session_id)
                .is_none_or(|current| snapshot.updated_at >= current.updated_at);
            if replace {
                newest.insert(snapshot.session_id.clone(), snapshot);
            }
        }
    }
    // Only files that are gone from the folders just read are forgotten: another read may be keeping its own.
    let mut shared = cache
        .lock()
        .map_err(|_| "The ops snapshot cache is unavailable.".to_string())?;
    shared
        .retain(|path, _| seen.contains(path) || !roots.iter().any(|root| path.starts_with(root)));
    shared.extend(cached.into_iter().filter(|(path, _)| seen.contains(path)));
    drop(shared);
    let mut snapshots: Vec<_> = newest.into_values().collect();
    snapshots.sort_by(|left, right| left.session_id.cmp(&right.session_id));
    Ok(snapshots)
}

fn parse_snapshot(text: &str) -> Option<OpsSnapshot> {
    let raw: Value = serde_json::from_str(text).ok()?;
    if raw.get("v")?.as_i64()? != 1 {
        return None;
    }
    let session_id = raw.get("sessionId")?.as_str()?.trim();
    let mut updated_at = raw.get("updatedAt")?.as_i64()?;
    if session_id.is_empty() || updated_at < 0 {
        return None;
    }
    if updated_at < 100_000_000_000 {
        updated_at = updated_at.saturating_mul(1000);
    }
    let plan = raw.get("plan").and_then(|value| {
        let total = value.get("total")?.as_f64()?;
        if !total.is_finite() || total < 0.0 {
            return None;
        }
        let done = value
            .get("done")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            .clamp(0.0, total);
        let title = value
            .get("title")
            .and_then(Value::as_str)
            .map(str::to_string);
        Some((title, done, total))
    });
    let agents = raw.get("agents").and_then(Value::as_array);
    let running_agents = agents
        .into_iter()
        .flatten()
        .filter(|agent| agent.get("status").and_then(Value::as_str) == Some("running"))
        .count();
    let files = raw
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .rev()
        .filter_map(|file| file.get("path").and_then(Value::as_str))
        .filter(|path| !path.is_empty())
        .take(40)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(str::to_string)
        .collect();
    let latest_check = raw
        .get("checks")
        .and_then(Value::as_array)
        .and_then(|checks| {
            checks.iter().max_by(|left, right| {
                left.get("at")
                    .and_then(Value::as_i64)
                    .cmp(&right.get("at").and_then(Value::as_i64))
            })
        })
        .and_then(|check| {
            let kind = check.get("kind")?.as_str()?;
            let ok = check.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let summary = check
                .get("summary")
                .and_then(Value::as_str)
                .map(str::to_string);
            Some((kind.to_string(), ok, summary))
        });
    Some(OpsSnapshot {
        session_id: session_id.to_string(),
        updated_at,
        ended: raw.get("ended").and_then(Value::as_bool).unwrap_or(false),
        model: raw.get("model").and_then(Value::as_str).map(str::to_string),
        plan,
        running_agents,
        files,
        latest_check,
    })
}
