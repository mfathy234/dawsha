//! The session's own sub-agents: Claude's transcripts beside the session log, and the rollouts Codex spawned.

use super::{ChatReader, Role};
use dawsha_agents::inventory::{ChatInventory, InventoryHelper, InventoryParser};
use dawsha_agents::worker_logs::{WorkerRow, WorkerState};
use dawsha_agents::workers::AgentKind;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const HELPERS_MAX: usize = 40;
const QUIET_MS: i64 = 15 * 60 * 1000;
const LIST_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Debug, Clone)]
struct CodexHelper {
    id: String,
    parent: String,
    label: String,
    role: String,
    cwd: String,
    started_at_ms: i64,
}

#[derive(Debug, Default)]
pub(super) struct HelperCache {
    meta: HashMap<PathBuf, (SystemTime, Value)>,
    /// What each rollout's first line said; `None` for one that is not a helper's.
    rollouts: HashMap<PathBuf, Option<CodexHelper>>,
    listed: Option<(Instant, Vec<PathBuf>)>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

fn state_word(state: WorkerState) -> &'static str {
    match state {
        WorkerState::Running => "running",
        WorkerState::Done => "done",
        WorkerState::Stopped => "stopped",
        WorkerState::Failed => "failed",
    }
}

fn helper(id: &str, label: &str, kind: &str, row: WorkerRow) -> InventoryHelper {
    InventoryHelper {
        id: id.to_string(),
        label: label.chars().take(160).collect(),
        kind: kind.to_string(),
        model: row.model,
        status: state_word(row.state).to_string(),
        tokens: row.tokens,
        activity: row.activity,
        recent: row.recent,
        result: row.result,
        started_at_ms: row.started_at_ms,
        ended_at_ms: row.ended_at_ms,
    }
}

impl ChatReader {
    /// One helper's row, with what it used folded into the session's inventory.
    fn helper_row(
        &mut self,
        inventory: &mut ChatInventory,
        path: &Path,
        agent: AgentKind,
        id: &str,
        cwd: &str,
    ) -> Result<Option<WorkerRow>, String> {
        let log = self.track(path, agent, Role::Helper)?;
        if let Some(child) = log.inventory.as_ref().map(InventoryParser::snapshot) {
            merge(inventory, child);
        }
        Ok(log.row.as_ref().map(|parser| {
            let alive =
                parser.last_time() == 0 || now_ms().saturating_sub(parser.last_time()) < QUIET_MS;
            parser.row(id, cwd, parser.first_time(), alive)
        }))
    }

    pub(super) fn claude_helpers(
        &mut self,
        inventory: &mut ChatInventory,
        session_log: &Path,
        session_id: &str,
    ) -> Result<(), String> {
        let Some(project) = session_log.parent() else {
            return Ok(());
        };
        let folder = match std::fs::canonicalize(project.join(session_id).join("subagents")) {
            Ok(path) if path.starts_with(project) && path.is_dir() => path,
            Ok(_) => return Err("The Claude helper folder is outside its project.".to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err("The Claude helper folder could not be resolved.".to_string()),
        };
        let entries = std::fs::read_dir(&folder)
            .map_err(|_| "The Claude helper folder could not be read.".to_string())?;
        let mut found = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|name| name.strip_prefix("agent-")?.strip_suffix(".meta.json"))
                .filter(|id| valid_id(id))
            else {
                continue;
            };
            let Some(details) = self.helper_meta(&entry.path(), &folder)? else {
                continue;
            };
            let Ok(log) = std::fs::canonicalize(folder.join(format!("agent-{id}.jsonl"))) else {
                continue;
            };
            if !log.starts_with(&folder) || !log.is_file() {
                continue;
            }
            let text = |key: &str| {
                details
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
            };
            let label = text("description").unwrap_or("Claude helper");
            let Some(row) = self.helper_row(inventory, &log, AgentKind::Claude, id, label)? else {
                continue;
            };
            let mut row = helper(id, label, text("agentType").unwrap_or("agent"), row);
            if details.get("finished").and_then(Value::as_bool) == Some(true) {
                row.status = "done".to_string();
            }
            if let Some(model) = text("model") {
                row.model = model.to_string();
            }
            found.push(row);
        }
        found.sort_by_key(|helper| std::cmp::Reverse(helper.started_at_ms));
        found.truncate(HELPERS_MAX);
        inventory.helpers = found;
        Ok(())
    }

    fn helper_meta(&mut self, path: &Path, folder: &Path) -> Result<Option<Value>, String> {
        let path = std::fs::canonicalize(path)
            .map_err(|_| "A Claude helper file could not be resolved.".to_string())?;
        if !path.starts_with(folder) || !path.is_file() {
            return Ok(None);
        }
        let meta = std::fs::metadata(&path)
            .map_err(|_| "A Claude helper file could not be inspected.".to_string())?;
        let modified = meta.modified().unwrap_or(UNIX_EPOCH);
        if meta.len() > 64 * 1024 {
            return Ok(None);
        }
        if let Some((_, known)) = self
            .helpers
            .meta
            .get(&path)
            .filter(|(at, _)| *at == modified)
        {
            return Ok(Some(known.clone()));
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|_| "A Claude helper file could not be read.".to_string())?;
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return Ok(None);
        };
        self.helpers.meta.insert(path, (modified, value.clone()));
        Ok(Some(value))
    }

    pub(super) fn codex_helpers(
        &mut self,
        inventory: &mut ChatInventory,
        sessions: &Path,
        parent_id: &str,
        now: Instant,
    ) -> Result<(), String> {
        let stale = self
            .helpers
            .listed
            .as_ref()
            .is_none_or(|(at, _)| now.saturating_duration_since(*at) >= LIST_EVERY);
        if stale {
            let paths =
                dawsha_agents::workers::recent_rollout_paths(sessions, SystemTime::now(), 200);
            self.helpers.listed = Some((now, paths));
        }
        let paths = self
            .helpers
            .listed
            .as_ref()
            .map(|(_, paths)| paths.clone())
            .unwrap_or_default();
        let mut found = Vec::new();
        for path in paths {
            let Some(meta) = self.codex_meta(&path)? else {
                continue;
            };
            if meta.parent != parent_id {
                continue;
            }
            let Some(row) =
                self.helper_row(inventory, &path, AgentKind::Codex, &meta.id, &meta.cwd)?
            else {
                continue;
            };
            let started = row.started_at_ms.max(meta.started_at_ms);
            let mut row = helper(&meta.id, &meta.label, &meta.role, row);
            row.started_at_ms = started;
            found.push(row);
        }
        if !found.is_empty() {
            found.sort_by_key(|helper| std::cmp::Reverse(helper.started_at_ms));
            found.truncate(HELPERS_MAX);
            inventory.helpers = found;
        }
        Ok(())
    }

    fn codex_meta(&mut self, path: &Path) -> Result<Option<CodexHelper>, String> {
        if let Some(known) = self.helpers.rollouts.get(path) {
            return Ok(known.clone());
        }
        let first = dawsha_timeline::log_tail::read_lines(path, 0, 64 * 1024)
            .map_err(|_| "A Codex helper log could not be read.".to_string())?;
        let Some(line) = first.text.lines().next() else {
            return Ok(None);
        };
        let found = codex_head(line);
        self.helpers
            .rollouts
            .insert(path.to_path_buf(), found.clone());
        Ok(found)
    }
}

fn codex_head(line: &str) -> Option<CodexHelper> {
    let meta = dawsha_agents::codex::parse_meta(line)?;
    if !meta.subagent || !valid_id(&meta.session_id) {
        return None;
    }
    let record = serde_json::from_str::<Value>(line).ok()?;
    let payload = record.get("payload")?;
    let spawned = |key: &str| {
        payload
            .pointer(&format!("/source/subagent/thread_spawn/{key}"))
            .or_else(|| payload.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
    };
    let role = Some(spawned("agent_role"))
        .filter(|role| !role.is_empty())
        .unwrap_or("agent");
    let label = [spawned("agent_path"), spawned("agent_nickname"), role]
        .into_iter()
        .find(|value| !value.trim().is_empty())
        .unwrap_or("Codex helper");
    Some(CodexHelper {
        parent: spawned("parent_thread_id").to_string(),
        label: label.to_string(),
        role: role.to_string(),
        cwd: meta.cwd,
        started_at_ms: payload
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(dawsha_timeline::transcript::parse_time)
            .unwrap_or(0),
        id: meta.session_id,
    })
}

/// Adds what a helper used to the session's own inventory.
fn merge(parent: &mut ChatInventory, child: ChatInventory) {
    parent.commands.count = parent.commands.count.saturating_add(child.commands.count);
    parent.commands.failed = parent.commands.failed.saturating_add(child.commands.failed);
    parent
        .commands
        .recent
        .extend(child.commands.recent.into_iter().map(|mut command| {
            command.by_helper = true;
            command
        }));
    parent
        .commands
        .recent
        .sort_by_key(|command| std::cmp::Reverse(command.at_ms));
    parent.commands.recent.truncate(100);
    for connector in child.connectors {
        if let Some(current) = parent
            .connectors
            .iter_mut()
            .find(|entry| entry.name == connector.name)
        {
            current.calls = current.calls.saturating_add(connector.calls);
            current.failed = current.failed.saturating_add(connector.failed);
            current.recent.extend(connector.recent);
            let extra = current.recent.len().saturating_sub(20);
            current.recent.drain(..extra);
        } else {
            parent.connectors.push(connector);
        }
    }
    for skill in child.skills {
        if let Some(current) = parent
            .skills
            .iter_mut()
            .find(|entry| entry.name == skill.name)
        {
            current.uses = current.uses.saturating_add(skill.uses);
        } else {
            parent.skills.push(skill);
        }
    }
    for mut file in child.files {
        file.by_helper = true;
        if let Some(current) = parent.files.iter_mut().find(|f| f.path == file.path) {
            current.reads = current.reads.saturating_add(file.reads);
            current.edits = current.edits.saturating_add(file.edits);
            current.created |= file.created;
            current.added = current.added.saturating_add(file.added);
            current.removed = current.removed.saturating_add(file.removed);
            current.last_at_ms = current.last_at_ms.max(file.last_at_ms);
            current.via_shell &= file.via_shell;
        } else {
            parent.files.push(file);
        }
    }
    parent.artifacts.extend(child.artifacts);
    parent
        .artifacts
        .sort_by_key(|artifact| std::cmp::Reverse(artifact.last_at_ms));
    for file in child.files_read {
        if !parent.files_read.contains(&file) {
            parent.files_read.push(file);
        }
    }
    parent.command_windows.extend(child.command_windows);
    parent.commits.extend(child.commits);
    parent.pull_commands.extend(child.pull_commands);
    for pull in child.pulls {
        if !parent
            .pulls
            .iter()
            .any(|existing| existing.url.eq_ignore_ascii_case(&pull.url))
        {
            parent.pulls.push(pull);
        }
    }
    parent
        .connectors
        .sort_by(|left, right| left.name.cmp(&right.name));
    parent
        .skills
        .sort_by(|left, right| left.name.cmp(&right.name));
}
