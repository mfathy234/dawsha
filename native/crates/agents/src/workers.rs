//! Cross-agent worker identity, log matching, status and persisted links.

pub use crate::worker_discovery::{
    discover_session_logs, discover_session_logs_cached, find_session_log, match_sessions,
    recent_rollout_paths, HeadCache, SessionCandidate,
};
pub use crate::worker_links::{LinkFile, LinkRecord};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// The two agent families that can launch non-interactive workers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentKind {
    /// Claude Code.
    Claude,
    /// Codex.
    Codex,
}

impl AgentKind {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
    fn id_key(self) -> &'static str {
        match self {
            Self::Claude => "CLAUDE_CODE_SESSION_ID",
            Self::Codex => "CODEX_THREAD_ID",
        }
    }
}

/// The identity and lineage needed from one running agent process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessRecord {
    /// Operating system process id.
    pub pid: u32,
    /// Process parent id.
    pub parent_pid: u32,
    /// Agent executable kind.
    pub agent: AgentKind,
    /// Whether its command is a non-interactive run.
    pub worker_command: bool,
    /// Worker process working directory.
    pub cwd: String,
    /// Process creation time.
    pub started_at: SystemTime,
    /// Its own session id, when discovered from its session file or log.
    pub session_id: Option<String>,
    /// Inherited Claude session id, if present.
    pub claude_id: Option<String>,
    /// Inherited Codex thread id, if present.
    pub codex_id: Option<String>,
}

impl ProcessRecord {
    /// Makes a process record from its pid, kind and argument vector.
    pub fn new(pid: u32, agent: AgentKind, args: Vec<String>) -> Self {
        Self {
            pid,
            parent_pid: 0,
            agent,
            worker_command: parse_agent_command(agent, &args).is_some(),
            cwd: String::new(),
            started_at: SystemTime::UNIX_EPOCH,
            session_id: None,
            claude_id: None,
            codex_id: None,
        }
    }

    /// Adds validated inherited identifiers to a process record.
    pub fn with_ids(mut self, claude_id: Option<&str>, codex_id: Option<&str>) -> Self {
        self.claude_id = claude_id.filter(|id| valid_id(id)).map(str::to_string);
        self.codex_id = codex_id.filter(|id| valid_id(id)).map(str::to_string);
        self
    }

    /// Adds a validated session id discovered for this process.
    pub fn with_session(mut self, session_id: &str) -> Self {
        self.session_id = valid_id(session_id).then(|| session_id.to_string());
        self
    }

    /// Sets the operating system parent process id.
    pub fn with_parent(mut self, parent_pid: u32) -> Self {
        self.parent_pid = parent_pid;
        self
    }

    /// Sets process location details used to match its own session log.
    pub fn with_location(mut self, cwd: impl Into<String>, started_at: SystemTime) -> Self {
        self.cwd = cwd.into();
        self.started_at = started_at;
        self
    }
}

/// Recognizes only `codex ... exec` and `claude ... -p|--print` commands.
pub fn parse_agent_command(agent: AgentKind, args: &[String]) -> Option<AgentKind> {
    let rest = args.get(1..)?;
    let interactive_daemon = rest
        .iter()
        .any(|arg| arg == "--app-server" || arg == "app-server");
    if interactive_daemon {
        return None;
    }
    let accepted = match agent {
        AgentKind::Codex => rest.iter().any(|arg| arg == "exec"),
        AgentKind::Claude => rest.iter().any(|arg| arg == "-p" || arg == "--print"),
    };
    accepted.then_some(agent)
}

/// Extracts only the two approved identifiers from a UTF-16 environment block.
pub fn environment_ids(block: &[u16]) -> (Option<String>, Option<String>) {
    let text = String::from_utf16_lossy(block);
    let mut claude = None;
    let mut codex = None;
    for item in text.split('\0') {
        if let Some((key, value)) = item.split_once('=') {
            if key == AgentKind::Claude.id_key() && valid_id(value) {
                claude = Some(value.to_string());
            }
            if key == AgentKind::Codex.id_key() && valid_id(value) {
                codex = Some(value.to_string());
            }
        }
    }
    (claude, codex)
}

/// Chooses the nearest agent ancestor, or the worker-kind-specific inherited id when the chain is broken.
pub fn choose_parent(
    worker: &ProcessRecord,
    processes: &[ProcessRecord],
) -> Option<(AgentKind, String)> {
    if !worker.worker_command {
        return None;
    }
    let parent = processes
        .iter()
        .find(|process| process.pid == worker.parent_pid && worker.parent_pid != worker.pid);
    if let Some((agent, id)) = parent
        .and_then(|parent| {
            parent
                .session_id
                .as_deref()
                .filter(|id| valid_id(id))
                .map(|id| (parent.agent, id))
        })
        .filter(|(agent, id)| !(*agent == worker.agent && worker.session_id.as_deref() == Some(id)))
    {
        return Some((agent, id.to_string()));
    }
    let options = [AgentKind::Claude, AgentKind::Codex]
        .into_iter()
        .filter_map(|agent| inherited_id(worker, agent).map(|id| (agent, id)))
        .collect::<Vec<_>>();
    if options.len() == 1 {
        return Some((options[0].0, options[0].1.to_string()));
    }
    let preferred = parent.map_or(
        match worker.agent {
            AgentKind::Codex => AgentKind::Claude,
            AgentKind::Claude => AgentKind::Codex,
        },
        |record| record.agent,
    );
    options
        .into_iter()
        .find(|(agent, _)| *agent == preferred)
        .map(|(agent, id)| (agent, id.to_string()))
}

fn inherited_id(worker: &ProcessRecord, agent: AgentKind) -> Option<&str> {
    let value = match agent {
        AgentKind::Claude => worker.claude_id.as_deref(),
        AgentKind::Codex => worker.codex_id.as_deref(),
    }?;
    if !valid_id(value) || (worker.agent == agent && worker.session_id.as_deref() == Some(value)) {
        None
    } else {
        Some(value)
    }
}

/// One session log that could represent a process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogCandidate {
    /// Session id.
    pub id: String,
    /// Log working directory.
    pub cwd: String,
    /// Log start time.
    pub started: SystemTime,
}

/// Finds a unique same-folder log started within 60 seconds, excluding ids already consumed.
pub fn match_log(
    cwd: &str,
    started: SystemTime,
    logs: &[LogCandidate],
    consumed: &[String],
) -> Option<String> {
    let mut ranked = logs
        .iter()
        .filter(|log| valid_id(&log.id) && !consumed.contains(&log.id) && same_path(&log.cwd, cwd))
        .filter_map(|log| {
            started
                .duration_since(log.started)
                .or_else(|_| log.started.duration_since(started))
                .ok()
                .filter(|delta| *delta <= Duration::from_secs(60))
                .map(|delta| (delta, &log.id))
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|entry| entry.0);
    let best = ranked.first()?;
    if ranked.get(1).is_some_and(|next| next.0 == best.0) {
        return None;
    }
    Some(best.1.clone())
}

/// Finds session identifiers printed in a parent's tool results or thread-start events.
/// Only validated identifiers are returned; callers must still confirm an exact log exists.
pub fn printed_session_ids(text: &str) -> Vec<String> {
    let markers = ["session id:", "\"thread_id\":\"", "\"session_id\":\""];
    let mut ids = Vec::new();
    for marker in markers {
        let mut rest = text;
        while let Some(index) = rest.find(marker) {
            let after = &rest[index + marker.len()..];
            let candidate = after
                .trim_start_matches(char::is_whitespace)
                .trim_start_matches('"');
            let id: String = candidate
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
                .collect();
            if valid_id(&id) && !ids.contains(&id) {
                ids.push(id);
            }
            let advance = index.saturating_add(marker.len());
            if advance >= rest.len() {
                break;
            }
            rest = &rest[advance..];
        }
    }
    ids
}

/// Selects a printed id only when an exact non-interactive session log id exists.
pub fn printed_log_id(printed: &[String], non_interactive_log_ids: &[String]) -> Option<String> {
    let matches = printed
        .iter()
        .filter(|id| valid_id(id) && non_interactive_log_ids.iter().any(|log| log == *id))
        .collect::<Vec<_>>();
    (matches.len() == 1).then(|| matches[0].clone())
}

/// Reads the child session id from Claude's pid file after resolving it inside `sessions_dir`.
pub fn claude_session_file_id(path: &Path, sessions_dir: &Path) -> Option<String> {
    let root = fs::canonicalize(sessions_dir).ok()?;
    let resolved = fs::canonicalize(path).ok()?;
    if !resolved.starts_with(root) {
        return None;
    }
    let value = serde_json::from_str::<Value>(&fs::read_to_string(resolved).ok()?).ok()?;
    ["sessionId", "session_id", "id"].iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .filter(|id| valid_id(id))
            .map(str::to_string)
    })
}

fn same_path(left: &str, right: &str) -> bool {
    left.trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(right.trim_end_matches(['\\', '/']))
}

/// The helper row's process and log state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerStatus {
    /// Log running and process alive.
    Running,
    /// Finished turn in log.
    Done,
    /// Process ended without a finished turn.
    Stopped,
}

/// Computes status from process liveness, log running state and finished-turn evidence.
pub fn status(process_alive: bool, _log_running: bool, finished_turn: bool) -> WorkerStatus {
    if finished_turn {
        WorkerStatus::Done
    } else if process_alive {
        WorkerStatus::Running
    } else {
        WorkerStatus::Stopped
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
