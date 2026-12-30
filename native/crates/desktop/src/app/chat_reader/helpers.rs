//! The session's own sub-agents: Claude's transcripts beside the session log, and the rollouts Codex spawned.

use super::{ChatReader, Role};
use dawsha_agents::inventory::{
    merge_helper, merge_helpers, ChatInventory, InventoryHelper, InventoryParser,
};
use dawsha_agents::worker_logs::{WorkerRow, WorkerState};
use dawsha_agents::workers::AgentKind;
use dawsha_sessions::SessionHomes;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const HELPERS_MAX: usize = 40;
/// How much of a Codex log is read to find its first line.
const HEAD_BYTES: u64 = 64 * 1024;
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

type Stamp = (u64, SystemTime);

/// The helpers' files as their folder lists them, with each one's size and time: the details, and the logs by id. A
/// link is left out, so every file is in the folder itself.
fn helper_files(entries: std::fs::ReadDir) -> (Vec<(String, Stamp)>, HashMap<String, Stamp>) {
    let mut metas = Vec::new();
    let mut logs = HashMap::new();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let Some(name) = name.to_str().and_then(|name| name.strip_prefix("agent-")) else {
            continue;
        };
        let (id, details) = match name.strip_suffix(".meta.json") {
            Some(id) => (id, true),
            None => match name.strip_suffix(".jsonl") {
                Some(id) => (id, false),
                None => continue,
            },
        };
        let Ok(data) = entry.metadata() else {
            continue;
        };
        if !valid_id(id) || !data.is_file() {
            continue;
        }
        let stamp = (data.len(), data.modified().unwrap_or(UNIX_EPOCH));
        if details {
            metas.push((id.to_string(), stamp));
        } else {
            logs.insert(id.to_string(), stamp);
        }
    }
    (metas, logs)
}

/// One helper to read: its log, and what the list says about it.
struct Asked {
    path: PathBuf,
    id: String,
    /// The folder or the title its row starts from.
    about: String,
    /// The log's size and time in its folder's list, when it was listed.
    listed: Option<(u64, SystemTime)>,
}

impl ChatReader {
    /// The helpers' rows, in the order asked, with what they used folded into the session's inventory. A helper
    /// whose log is not read to its end yet has no row. Without `whole` only the rows are made: what hundreds of
    /// helpers used is a lot to add up for who does not ask.
    fn helper_rows(
        &mut self,
        inventory: &mut ChatInventory,
        session: &str,
        agent: AgentKind,
        asked: &[Asked],
        whole: bool,
    ) -> Result<Vec<Option<WorkerRow>>, String> {
        let stands = self.stands(inventory, agent, asked)?;
        if whole {
            self.add_up(inventory, session, asked, &stands);
        }
        let rows = asked.iter().map(|each| {
            let log = self.logs.get(&(each.path.clone(), Role::Helper))?;
            let parser = log.row.as_ref().filter(|_| !log.cut)?;
            let last = parser.last_time();
            let alive = last == 0
                || (now_ms().saturating_sub(last) < QUIET_MS && last >= self.helpers.begun_ms);
            Some(parser.row(&each.id, &each.about, parser.first_time(), alive))
        });
        Ok(rows.collect())
    }

    /// Reads on in the helpers' logs, and says how far each was read and whether it rests.
    fn stands(
        &mut self,
        inventory: &mut ChatInventory,
        agent: AgentKind,
        asked: &[Asked],
    ) -> Result<Vec<(u64, bool)>, String> {
        let mut stands = Vec::with_capacity(asked.len());
        for each in asked {
            let cwd = (agent == AgentKind::Codex).then(|| each.about.clone());
            self.found_log(&each.id, (agent, each.path.clone(), cwd));
            let known = self
                .logs
                .get_mut(&(each.path.clone(), Role::Helper))
                .filter(|log| each.listed.is_some_and(|listed| log.unchanged(listed)));
            if let Some(log) = known {
                self.tick = self.tick.wrapping_add(1);
                log.used = self.tick;
                stands.push(log.stand());
                continue;
            }
            let log = self.track(&each.path, agent, Role::Helper)?;
            inventory.truncated |= log.cut;
            stands.push(log.stand());
        }
        Ok(stands)
    }

    /// Adds what the helpers used to the session's inventory. The resting ones are added up once and kept.
    fn add_up(
        &mut self,
        inventory: &mut ChatInventory,
        session: &str,
        asked: &[Asked],
        stands: &[(u64, bool)],
    ) {
        let mut fold = std::mem::take(&mut self.helpers.fold);
        let moved = asked
            .iter()
            .zip(stands)
            .any(|(each, stand)| fold.logs.get(&each.path).is_some_and(|at| at != &stand.0));
        if moved || fold.session != session {
            fold = Fold::default();
            fold.session = session.to_string();
        }
        let mut resting = Vec::new();
        for (each, (offset, rests)) in asked.iter().zip(stands) {
            if fold.logs.contains_key(&each.path) {
                continue;
            }
            let log = self.logs.get(&(each.path.clone(), Role::Helper));
            let Some(parser) = log.and_then(|log| log.inventory.as_ref()) else {
                continue;
            };
            if *rests {
                resting.push(parser);
                fold.logs.insert(each.path.clone(), *offset);
            } else {
                merge_helper(inventory, parser.snapshot());
            }
        }
        let resting = resting.into_iter().map(InventoryParser::snapshot);
        merge_helpers(&mut fold.inventory, resting);
        if !fold.logs.is_empty() {
            merge_helper(inventory, fold.inventory.clone());
        }
        self.helpers.fold = fold;
    }

    pub(super) fn claude_helpers(
        &mut self,
        inventory: &mut ChatInventory,
        session_log: &Path,
        session_id: &str,
        whole: bool,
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
        let (metas, logs) = helper_files(entries);
        let mut listed = Vec::new();
        for (id, stamp) in metas {
            let Some(log) = logs.get(&id).copied() else {
                continue;
            };
            let meta = folder.join(format!("agent-{id}.meta.json"));
            let Some(details) = self.helper_meta(meta, stamp)? else {
                continue;
            };
            let text = |key: &str| {
                details
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
            };
            let label = text("description").unwrap_or("Claude helper").to_string();
            let asked = Asked {
                path: folder.join(format!("agent-{id}.jsonl")),
                id,
                about: label,
                listed: Some(log),
            };
            listed.push((log.1, asked, details));
        }
        // The newest first: they are what the panel shows while the rest is still to be read.
        listed.sort_by_key(|(modified, ..)| std::cmp::Reverse(*modified));
        listed.truncate(HELPERS_READ);
        let (asked, details): (Vec<Asked>, Vec<Value>) = listed
            .into_iter()
            .map(|(_, asked, details)| (asked, details))
            .unzip();
        let rows = self.helper_rows(inventory, session_id, AgentKind::Claude, &asked, whole)?;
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

    fn helper_meta(
        &mut self,
        path: PathBuf,
        (size, modified): (u64, SystemTime),
    ) -> Result<Option<Value>, String> {
        if size > 64 * 1024 {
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
        whole: bool,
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
                listed: None,
            });
            metas.push(meta);
        }
        let rows = self.helper_rows(inventory, parent_id, AgentKind::Codex, &asked, whole)?;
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
        let first = dawsha_timeline::log_tail::read_lines(path, 0, HEAD_BYTES)
            .map_err(|_| "A Codex helper log could not be read.".to_string())?;
        let found = match first.text.lines().next() {
            Some(line) => codex_head(line),
            // A first line too long to read stays that way; one still being written is asked again.
            None if std::fs::metadata(path).is_ok_and(|log| log.len() >= HEAD_BYTES) => None,
            None => return Ok(None),
        };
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
        self.helpers.begun_ms = begun_ms;
        let read = match agent {
            AgentKind::Claude => self.claude_helpers(&mut inventory, &path, session_id, false),
            AgentKind::Codex => {
                let sessions = homes.codex.join("sessions");
                self.codex_helpers(&mut inventory, &sessions, session_id, now, false)
            }
        };
        self.helpers.begun_ms = 0;
        read.map(|()| inventory.helpers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const FOLDER: &str = "C:\\work";
    const ID: &str = "12345678-1234-1234-1234-123456789abc";

    fn line(at: usize, id: &str) -> String {
        format!(
            "{{\"type\":\"assistant\",\"timestamp\":\"2026-12-22T06:{:02}:{:02}Z\",\"message\":{{\"model\":\"sonnet\",\"usage\":{{\"output_tokens\":14}},\"content\":[{{\"type\":\"tool_use\",\"id\":\"{id}-{at}\",\"name\":\"Bash\",\"input\":{{\"command\":\"cargo test {at}\"}}}},{{\"type\":\"tool_use\",\"id\":\"r{id}-{at}\",\"name\":\"Edit\",\"input\":{{\"file_path\":\"C:\\\\work\\\\src\\\\{id}\\\\{at}.rs\",\"old_string\":\"a\",\"new_string\":\"b\"}}}}]}}}}\n",
            at / 60 % 60,
            at % 60
        )
    }

    /// A session with `many` helpers that ended long ago.
    fn session(name: &str, many: usize, lines: usize) -> (PathBuf, SessionHomes, PathBuf) {
        let root = std::env::temp_dir().join(format!("dawsha-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let project = root
            .join("projects")
            .join(dawsha_agents::claude::project_slug(FOLDER));
        let folder = project.join(ID).join("subagents");
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(project.join(format!("{ID}.jsonl")), line(0, "main")).expect("log");
        for each in 0..many {
            let log = folder.join(format!("agent-h{each}.jsonl"));
            let text: String = (0..lines).map(|at| line(at, &format!("h{each}"))).collect();
            std::fs::write(&log, text).expect("helper log");
            std::fs::write(
                folder.join(format!("agent-h{each}.meta.json")),
                "{\"agentType\":\"Explore\",\"description\":\"Look\"}",
            )
            .expect("meta");
            let old = SystemTime::now() - Duration::from_secs(3600);
            let file = std::fs::File::options()
                .append(true)
                .open(&log)
                .expect("open");
            file.set_modified(old).expect("time");
        }
        let homes = SessionHomes {
            claude_projects: std::fs::canonicalize(root.join("projects")).expect("projects"),
            codex: root.join("codex"),
            agy: root.join("agy"),
        };
        (root, homes, folder)
    }

    #[test]
    fn the_news_of_the_helpers_reads_an_unchanged_log_once_and_sees_one_that_wakes() {
        let (root, homes, folder) = session("helper-news", 3, 2);
        let mut reader = ChatReader::default();
        let mut news = || {
            let now = Instant::now();
            let found = reader
                .helpers_of(&homes, "claude", ID, FOLDER, 0, now)
                .expect("read");
            let tokens: Vec<u64> = found.iter().map(|each| each.tokens).collect();
            (tokens, reader.stats.parses)
        };
        assert_eq!(news(), (vec![28, 28, 28], 3));
        assert_eq!(news().1, 3);
        let mut log = std::fs::File::options()
            .append(true)
            .open(folder.join("agent-h1.jsonl"))
            .expect("open");
        std::io::Write::write_all(&mut log, line(9, "h1").as_bytes()).expect("append");
        drop(log);
        let (mut tokens, parses) = news();
        tokens.sort_unstable();
        assert_eq!((tokens, parses), (vec![28, 28, 42], 4));
        // In this chat still gets what every helper did, after passes that left the totals out.
        let all = reader
            .inventory(&homes, "claude", ID, FOLDER, Instant::now())
            .expect("read");
        assert_eq!(all.files.len(), 1 + 2 + 3 + 2);
        let _ = std::fs::remove_dir_all(root);
    }
}
