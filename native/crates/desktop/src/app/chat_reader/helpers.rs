//! The session's own sub-agents: Claude's transcripts beside the session log, and the rollouts Codex spawned.

use super::{ChatReader, Role};
use dawsha_agents::inventory::{merge_helper, ChatInventory, InventoryHelper, InventoryParser};
use dawsha_agents::worker_logs::{WorkerRow, WorkerState};
use dawsha_agents::workers::AgentKind;
use dawsha_sessions::SessionHomes;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const HELPERS_MAX: usize = 40;
/// The newest helpers a session is read with.
const HELPERS_READ: usize = 1_000;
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
    fold: Fold,
    /// When the program of the session that is read began, in Unix milliseconds: a helper that was last heard of
    /// before that ended with the program it belonged to. 0 when it is not known.
    begun_ms: i64,
}

/// What a session's resting helpers used, added up once instead of on every pass.
#[derive(Debug, Default)]
struct Fold {
    session: String,
    /// Each helper in it, with how far its log was read.
    logs: HashMap<PathBuf, u64>,
    inventory: ChatInventory,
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

/// One helper to read: its log, and what the list says about it.
struct Asked {
    path: PathBuf,
    id: String,
    /// The folder or the title its row starts from.
    about: String,
}

impl ChatReader {
    /// The helpers' rows, in the order asked, with what they used folded into the session's inventory. A helper
    /// whose log is not read to its end yet has no row.
    fn helper_rows(
        &mut self,
        inventory: &mut ChatInventory,
        session: &str,
        agent: AgentKind,
        asked: &[Asked],
    ) -> Result<Vec<Option<WorkerRow>>, String> {
        let mut fold = std::mem::take(&mut self.helpers.fold);
        if fold.session != session {
            fold = Fold::default();
            fold.session = session.to_string();
        }
        let mut stands = Vec::with_capacity(asked.len());
        for each in asked {
            let cwd = (agent == AgentKind::Codex).then(|| each.about.clone());
            self.found_log(&each.id, (agent, each.path.clone(), cwd));
            let log = self.track(&each.path, agent, Role::Helper)?;
            inventory.truncated |= log.cut;
            stands.push(log.stand());
        }
        let moved = asked
            .iter()
            .zip(&stands)
            .any(|(each, stand)| fold.logs.get(&each.path).is_some_and(|at| at != &stand.0));
        if moved {
            fold = Fold::default();
            fold.session = session.to_string();
        }
        let mut rows = Vec::with_capacity(asked.len());
        for (each, (offset, resting)) in asked.iter().zip(stands) {
            let Some(log) = self.logs.get(&(each.path.clone(), Role::Helper)) else {
                rows.push(None);
                continue;
            };
            if !fold.logs.contains_key(&each.path) {
                if let Some(child) = log.inventory.as_ref().map(InventoryParser::snapshot) {
                    if resting {
                        merge_helper(&mut fold.inventory, child);
                        fold.logs.insert(each.path.clone(), offset);
                    } else {
                        merge_helper(inventory, child);
                    }
                }
            }
            let row = log.row.as_ref().filter(|_| !log.cut).map(|parser| {
                let last = parser.last_time();
                let alive = last == 0
                    || (now_ms().saturating_sub(last) < QUIET_MS && last >= self.helpers.begun_ms);
                parser.row(&each.id, &each.about, parser.first_time(), alive)
            });
            rows.push(row);
        }
        if !fold.logs.is_empty() {
            merge_helper(inventory, fold.inventory.clone());
        }
        self.helpers.fold = fold;
        Ok(rows)
    }

    pub(super) fn claude_helpers(
        &mut self,
        inventory: &mut ChatInventory,
        session_log: &Path,
        session_id: &str,
    ) -> Result<(), String> {
        // Only a helper with a log of its own says how it stands.
        inventory.helpers.clear();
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
        let mut listed = Vec::new();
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
            let label = text("description").unwrap_or("Claude helper").to_string();
            let modified = std::fs::metadata(&log).and_then(|log| log.modified());
            let asked = Asked {
                path: log,
                id: id.to_string(),
                about: label,
            };
            listed.push((modified.unwrap_or(UNIX_EPOCH), asked, details));
        }
        // The newest first: they are what the panel shows while the rest is still to be read.
        listed.sort_by_key(|(modified, ..)| std::cmp::Reverse(*modified));
        listed.truncate(HELPERS_READ);
        let (asked, details): (Vec<Asked>, Vec<Value>) = listed
            .into_iter()
            .map(|(_, asked, details)| (asked, details))
            .unzip();
        let rows = self.helper_rows(inventory, session_id, AgentKind::Claude, &asked)?;
        let mut found = Vec::new();
        for ((asked, details), row) in asked.iter().zip(details).zip(rows) {
            let Some(row) = row else {
                continue;
            };
            let text = |key: &str| {
                details
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
            };
            let kind = text("agentType").unwrap_or("agent");
            let mut row = helper(&asked.id, &asked.about, kind, row);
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
        let mut asked = Vec::new();
        let mut metas = Vec::new();
        for path in paths {
            let Some(meta) = self.codex_meta(&path)? else {
                continue;
            };
            if meta.parent != parent_id {
                continue;
            }
            asked.push(Asked {
                path,
                id: meta.id.clone(),
                about: meta.cwd.clone(),
            });
            metas.push(meta);
        }
        let rows = self.helper_rows(inventory, parent_id, AgentKind::Codex, &asked)?;
        let mut found = Vec::new();
        for (meta, row) in metas.into_iter().zip(rows) {
            let Some(row) = row else {
                continue;
            };
            let started = row.started_at_ms.max(meta.started_at_ms);
            let mut row = helper(&meta.id, &meta.label, &meta.role, row);
            row.started_at_ms = started;
            found.push(row);
        }
        found.sort_by_key(|helper| std::cmp::Reverse(helper.started_at_ms));
        found.truncate(HELPERS_MAX);
        inventory.helpers = found;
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

impl ChatReader {
    /// The session's own helpers, without reading the rest of what it used.
    pub(in crate::app) fn helpers_of(
        &mut self,
        homes: &SessionHomes,
        agent_name: &str,
        session_id: &str,
        folder: &str,
        begun_ms: i64,
        now: Instant,
    ) -> Result<Vec<InventoryHelper>, String> {
        let Some((agent, path)) = self.session_log(homes, agent_name, session_id, folder)? else {
            return Ok(Vec::new());
        };
        self.left = super::tail::READ_BUDGET;
        let mut inventory = ChatInventory::default();
        // In this chat keeps the totals of the session it shows; this pass must not throw them away.
        let fold = std::mem::take(&mut self.helpers.fold);
        self.helpers.begun_ms = begun_ms;
        let read = match agent {
            AgentKind::Claude => self.claude_helpers(&mut inventory, &path, session_id),
            AgentKind::Codex => {
                let sessions = homes.codex.join("sessions");
                self.codex_helpers(&mut inventory, &sessions, session_id, now)
            }
        };
        self.helpers.fold = fold;
        self.helpers.begun_ms = 0;
        read.map(|()| inventory.helpers)
    }
}
