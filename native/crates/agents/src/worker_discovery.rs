//! Finds non-interactive session logs and matches them to fakeable process snapshots.

use crate::workers::{AgentKind, LogCandidate, ProcessRecord};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A validated non-interactive session log, matched by agent, folder and start time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCandidate {
    /// Agent that wrote the log.
    pub agent: AgentKind,
    /// Validated session id.
    pub id: String,
    /// Working directory declared by the session log.
    pub cwd: String,
    /// Process or session start time.
    pub started: SystemTime,
    /// Canonical path inside the agent's session folder.
    pub path: PathBuf,
}

/// Finds recent non-interactive Claude and Codex logs under the caller-provided agent homes.
/// Every returned path is canonical and remains inside its corresponding session root.
pub fn discover_session_logs(
    claude_projects: &Path,
    codex_sessions: &Path,
    now: SystemTime,
) -> Vec<SessionCandidate> {
    let mut found = Vec::new();
    if let Ok(root) = fs::canonicalize(claude_projects) {
        for project in entries(&root) {
            if let Ok(project) = fs::canonicalize(project) {
                if !project.starts_with(&root) || !project.is_dir() {
                    continue;
                }
                for path in entries(&project) {
                    let Some(id) = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .and_then(crate::claude::session_id)
                    else {
                        continue;
                    };
                    if let Some(candidate) = claude_candidate_at(&root, path, id, Some(now)) {
                        found.push(candidate);
                    }
                }
            }
        }
    }
    if let Ok(root) = fs::canonicalize(codex_sessions) {
        let mut files = Vec::new();
        collect_rollouts(&root, &root, 4, &mut files);
        for path in files {
            if let Some(candidate) = codex_candidate_at(&root, path, Some(now)) {
                found.push(candidate);
            }
        }
    }
    found
}

/// Finds one exact worker log by id, including older logs already named by a saved link.
pub fn find_session_log(
    agent: AgentKind,
    id: &str,
    claude_projects: &Path,
    codex_sessions: &Path,
) -> Option<SessionCandidate> {
    if !valid_id(id) {
        return None;
    }
    match agent {
        AgentKind::Claude => {
            let root = fs::canonicalize(claude_projects).ok()?;
            for project in entries(&root) {
                let Ok(project) = fs::canonicalize(project) else {
                    continue;
                };
                if !project.starts_with(&root) || !project.is_dir() {
                    continue;
                }
                let path = project.join(format!("{id}.jsonl"));
                if path.is_file() {
                    return claude_candidate_at(&root, path, id.to_string(), None);
                }
            }
            None
        }
        AgentKind::Codex => {
            let root = fs::canonicalize(codex_sessions).ok()?;
            let mut files = Vec::new();
            collect_rollouts(&root, &root, 4, &mut files);
            let path = files.into_iter().find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .and_then(crate::codex::rollout_id)
                    .as_deref()
                    == Some(id)
            })?;
            codex_candidate_at(&root, path, None)
        }
    }
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect()
}

fn collect_rollouts(root: &Path, folder: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    for path in entries(folder) {
        let Ok(resolved) = fs::canonicalize(&path) else {
            continue;
        };
        if !resolved.starts_with(root) {
            continue;
        }
        if resolved.is_dir() {
            collect_rollouts(root, &resolved, depth - 1, files);
        } else if resolved
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(".jsonl"))
        {
            files.push(resolved);
        }
    }
}

fn claude_candidate_at(
    root: &Path,
    path: PathBuf,
    id: String,
    now: Option<SystemTime>,
) -> Option<SessionCandidate> {
    let resolved = fs::canonicalize(path).ok()?;
    if !resolved.starts_with(root) || now.is_some_and(|now| !recent(&resolved, now)) {
        return None;
    }
    let mut file = fs::File::open(&resolved).ok()?;
    let mut bytes = vec![0; 96 * 1024];
    use std::io::Read;
    let read = file.read(&mut bytes).ok()?;
    bytes.truncate(read);
    let text = String::from_utf8_lossy(&bytes);
    claude_head(&text).map(|(cwd, started)| SessionCandidate {
        agent: AgentKind::Claude,
        id,
        cwd,
        started,
        path: resolved,
    })
}

fn claude_head(text: &str) -> Option<(String, SystemTime)> {
    for line in text.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if record.get("entrypoint").and_then(Value::as_str) != Some("sdk-cli") {
            continue;
        }
        let cwd = record.get("cwd").and_then(Value::as_str)?.to_string();
        let started = record
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_time)?;
        return Some((cwd, started));
    }
    None
}

/// Matches each worker to one unambiguous same-agent log, using cwd and a 60-second start window.
pub fn match_sessions(
    processes: &[ProcessRecord],
    candidates: &[SessionCandidate],
) -> Vec<(u32, SessionCandidate)> {
    let mut pairs = Vec::new();
    for process in processes.iter().filter(|process| process.worker_command) {
        for candidate in candidates
            .iter()
            .filter(|candidate| candidate.agent == process.agent)
        {
            if !same_path(&candidate.cwd, &process.cwd) {
                continue;
            }
            let Ok(gap) = process
                .started_at
                .duration_since(candidate.started)
                .or_else(|_| candidate.started.duration_since(process.started_at))
            else {
                continue;
            };
            if gap <= Duration::from_secs(60) {
                pairs.push((gap, process.pid, candidate));
            }
        }
    }
    pairs.sort_by_key(|pair| pair.0);
    let mut matched = Vec::new();
    let mut used_logs = Vec::<String>::new();
    let mut dropped_processes = Vec::<u32>::new();
    for (pair_index, (gap, pid, candidate)) in pairs.iter().enumerate() {
        if matched.iter().any(|(known, _)| known == pid)
            || dropped_processes.contains(pid)
            || used_logs.contains(&candidate.id)
        {
            continue;
        }
        let tied = pairs
            .iter()
            .enumerate()
            .any(|(other_index, (other_gap, other_pid, other))| {
                other_index != pair_index
                    && other_gap == gap
                    && ((other_pid == pid && !used_logs.contains(&other.id))
                        || (other.id == candidate.id
                            && !matched.iter().any(|(known, _)| known == other_pid)))
            });
        if tied {
            dropped_processes.push(*pid);
            continue;
        }
        matched.push((*pid, (*candidate).clone()));
        used_logs.push(candidate.id.clone());
    }
    matched
}

fn codex_candidate_at(
    root: &Path,
    path: PathBuf,
    now: Option<SystemTime>,
) -> Option<SessionCandidate> {
    if !path.starts_with(root) || now.is_some_and(|now| !recent(&path, now)) {
        return None;
    }
    let file = fs::File::open(&path).ok()?;
    let mut first = Vec::new();
    use std::io::{BufRead, Read};
    std::io::BufReader::new(file)
        .take(64 * 1024)
        .read_until(b'\n', &mut first)
        .ok()?;
    let line = String::from_utf8(first).ok()?;
    let meta = crate::codex::parse_meta(&line)?;
    if !meta.headless || meta.subagent || !valid_id(&meta.session_id) {
        return None;
    }
    let record = serde_json::from_str::<Value>(&line).ok()?;
    let timestamp = record.pointer("/payload/timestamp")?.as_str()?;
    let started = parse_time(timestamp)?;
    Some(SessionCandidate {
        agent: AgentKind::Codex,
        id: meta.session_id,
        cwd: meta.cwd,
        started,
        path,
    })
}

fn parse_time(value: &str) -> Option<SystemTime> {
    let parsed = chrono::DateTime::parse_from_rfc3339(value).ok()?;
    let milliseconds = parsed.timestamp_millis();
    if milliseconds < 0 {
        return None;
    }
    std::time::UNIX_EPOCH.checked_add(Duration::from_millis(u64::try_from(milliseconds).ok()?))
}

fn recent(path: &Path, now: SystemTime) -> bool {
    fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|modified| now.duration_since(modified).ok())
        .is_some_and(|age| age <= Duration::from_secs(24 * 60 * 60))
}

impl LogCandidate {
    /// Makes a candidate for matching.
    pub fn new(id: impl Into<String>, cwd: impl Into<String>, started: SystemTime) -> Self {
        Self {
            id: id.into(),
            cwd: cwd.into(),
            started,
        }
    }
}

fn same_path(left: &str, right: &str) -> bool {
    left.trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(right.trim_end_matches(['\\', '/']))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
