//! What the In this chat tab remembers between reads: parser state and file offsets per log, so an unchanged session
//! is not parsed again, asks Git nothing and lists no processes.

mod agy;
mod helpers;
mod tail;
mod workers;

use dawsha_agents::inventory::{
    merge_pull_state, ChatInventory, GeneratedFile, InventoryAgent, InventoryParser, PullCommand,
    PullRequest,
};
use dawsha_agents::worker_logs::{printed_ids_from_tool_results, WorkerLogParser};
use dawsha_agents::workers::AgentKind;
use dawsha_sessions::timeline::log_locator;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use dawsha_winsafe::agent_processes::ProcessSnapshot;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// More than the helpers one session is read with, so no log is dropped and read again on every pass.
const LOGS_MAX: usize = 1_200;
const PRINTED_MAX: usize = 100;
/// A helper's log that long without a word is taken as finished.
const RESTED: Duration = Duration::from_secs(60);
const GIT_EVERY: Duration = Duration::from_secs(10);
/// How long a folder's list is taken at its word for a helper that rests.
const LOOK_EVERY: Duration = Duration::from_secs(60);

/// How much work the reads have done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReaderStats {
    /// Logs that had new records to parse.
    pub parses: usize,
    /// Times Git was asked for changed files.
    pub git_runs: usize,
    /// Times the processes were listed.
    pub listings: usize,
}

/// Which parsers a log feeds: the focused session, one of its helpers, or a linked worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Role {
    Session,
    Helper,
    Worker,
}

#[derive(Debug)]
struct Log {
    agent: AgentKind,
    cursor: Option<tail::Cursor>,
    inventory: Option<InventoryParser>,
    row: Option<WorkerLogParser>,
    /// Session ids the focused session's command output printed.
    printed: Vec<String>,
    /// Whether part of the log is still to be read, or was left out.
    cut: bool,
    used: u64,
    /// When the file itself was last asked, and not only its folder.
    looked: Instant,
}

impl Log {
    fn new(agent: AgentKind, role: Role) -> Self {
        let inventory = match agent {
            AgentKind::Claude => InventoryAgent::Claude,
            AgentKind::Codex => InventoryAgent::Codex,
        };
        Self {
            agent,
            cursor: None,
            inventory: (role != Role::Worker).then(|| InventoryParser::new(inventory)),
            row: (role != Role::Session).then(|| WorkerLogParser::new(agent)),
            printed: Vec::new(),
            cut: false,
            used: 0,
            looked: Instant::now(),
        }
    }

    /// Whether the folder's list shows this log as it was when it was read to its end. A list can be late for a file
    /// that is held open, so the file itself is still asked now and then.
    fn unchanged(&self, listed: (u64, SystemTime)) -> bool {
        self.stand().1
            && self.looked.elapsed() < LOOK_EVERY
            && self.cursor.is_some_and(|at| at.is_at(listed))
    }

    /// How far the log was read, and whether it is read to its end and has rested since.
    fn stand(&self) -> (u64, bool) {
        self.cursor.map_or((0, false), |at| {
            (at.offset(), !self.cut && at.rested(RESTED))
        })
    }

    fn feed(&mut self, role: Role, text: &str) {
        if let Some(inventory) = &mut self.inventory {
            inventory.feed(text);
        }
        if let Some(row) = &mut self.row {
            row.feed(text);
        }
        if role == Role::Session {
            for id in printed_ids_from_tool_results(self.agent, text) {
                if !self.printed.contains(&id) {
                    self.printed.push(id);
                }
            }
            let extra = self.printed.len().saturating_sub(PRINTED_MAX);
            self.printed.drain(..extra);
        }
    }
}

#[derive(Debug)]
struct Git {
    checked_at: Instant,
    event_at: i64,
    files: Vec<GeneratedFile>,
}

/// A helper's log, whose it is, and the folder it works in when that is known.
pub(in crate::app) type FoundLog = (AgentKind, PathBuf, Option<String>);

/// The reader's memory. One lives as long as the window.
#[derive(Debug, Default)]
pub struct ChatReader {
    /// Lists the agent processes; the real Windows listing when `None`.
    list: Option<fn() -> Result<ProcessSnapshot, String>>,
    stats: ReaderStats,
    logs: HashMap<(PathBuf, Role), Log>,
    /// Where the log of each helper and worker was found, by its id.
    found_logs: HashMap<String, FoundLog>,
    tick: u64,
    paths: HashMap<String, PathBuf>,
    git: HashMap<String, Git>,
    remotes: HashMap<String, Option<String>>,
    helpers: helpers::HelperCache,
    workers: workers::WorkerCache,
    antigravity: agy::AgyCache,
    /// What this pass may still read; the rest waits for the next one.
    left: u64,
}

/// The link of the one listed pull request with the command's number, when there is just one.
fn only_with(pulls: &[PullRequest], command: &PullCommand) -> Option<String> {
    let end = match command.host.as_str() {
        "github" => format!("/pull/{}", command.number),
        _ => format!("/pullrequest/{}", command.number),
    };
    let mut same = pulls.iter().filter(|pull| pull.url.ends_with(&end));
    let found = same.next()?;
    same.next().is_none().then(|| found.url.clone())
}

fn agent_of(name: &str) -> Option<(AgentKind, LogAgent)> {
    match name {
        "claude" => Some((AgentKind::Claude, LogAgent::Claude)),
        "codex" => Some((AgentKind::Codex, LogAgent::Codex)),
        _ => None,
    }
}

impl ChatReader {
    /// Where the last reads found the log of this helper or worker.
    pub(in crate::app) fn log_of(&self, id: &str) -> Option<FoundLog> {
        self.found_logs.get(id).cloned()
    }

    fn found_log(&mut self, id: &str, log: FoundLog) {
        if self.found_logs.len() >= LOGS_MAX && !self.found_logs.contains_key(id) {
            self.found_logs.clear();
        }
        self.found_logs.insert(id.to_string(), log);
    }

    /// The focused session's log, resolved and confined to its agent's folder.
    fn session_log(
        &mut self,
        homes: &SessionHomes,
        agent_name: &str,
        session_id: &str,
        folder: &str,
    ) -> Result<Option<(AgentKind, PathBuf)>, String> {
        let Some((agent, log_agent)) = agent_of(agent_name) else {
            return Ok(None);
        };
        let key = format!("{agent_name}:{session_id}:{folder}");
        if let Some(path) = self.paths.get(&key).filter(|path| path.is_file()) {
            return Ok(Some((agent, path.clone())));
        }
        let request = LogRequest {
            agent: log_agent,
            session_id: Some(session_id.to_string()),
            folder: folder.to_string(),
            version: None,
        };
        let Some(path) = log_locator(homes.clone())(&request) else {
            return Ok(None);
        };
        let root = match agent {
            AgentKind::Claude => homes.claude_projects.clone(),
            AgentKind::Codex => homes.codex.join("sessions"),
        };
        let root = std::fs::canonicalize(root)
            .map_err(|_| "The session log folder could not be resolved.".to_string())?;
        let path = std::fs::canonicalize(path)
            .map_err(|_| "The session log could not be resolved.".to_string())?;
        if !path.starts_with(&root) || !path.is_file() {
            return Err("The session log is outside its agent folder.".to_string());
        }
        self.paths.insert(key, path.clone());
        Ok(Some((agent, path)))
    }

    /// Feeds the records appended to a log since the last read into its parsers.
    fn track(&mut self, path: &Path, agent: AgentKind, role: Role) -> Result<&Log, String> {
        let key = (path.to_path_buf(), role);
        self.tick = self.tick.wrapping_add(1);
        if self.logs.len() >= LOGS_MAX && !self.logs.contains_key(&key) {
            let oldest = self
                .logs
                .iter()
                .min_by_key(|(_, log)| log.used)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                self.logs.remove(&oldest);
            }
        }
        let log = self
            .logs
            .entry(key)
            .or_insert_with(|| Log::new(agent, role));
        log.used = self.tick;
        log.looked = Instant::now();
        // A worker's row needs only how it ended; the session and its helpers need everything.
        let whole = role != Role::Worker;
        let mut parsed = false;
        loop {
            if self.left == 0 {
                if whole {
                    log.cut = tail::unread(path, log.cursor.as_ref());
                }
                break;
            }
            let delta = tail::read_delta(path, &mut log.cursor, whole)?;
            if delta.reset {
                let cursor = log.cursor;
                *log = Log::new(agent, role);
                log.cursor = cursor;
                log.cut = delta.cut;
                log.used = self.tick;
            }
            if whole {
                log.cut = delta.more;
            }
            if !delta.text.is_empty() {
                parsed = true;
                log.feed(role, &delta.text);
            }
            self.left = self.left.saturating_sub(delta.used);
            if !delta.more {
                break;
            }
        }
        if parsed {
            self.stats.parses += 1;
        }
        Ok(log)
    }

    /// Everything the focused session used, from its log, its helpers' logs and its repositories.
    pub fn inventory(
        &mut self,
        homes: &SessionHomes,
        agent_name: &str,
        session_id: &str,
        folder: &str,
        now: Instant,
    ) -> Result<ChatInventory, String> {
        if agent_name == "agy" {
            return self.agy_inventory(homes, session_id, folder, now);
        }
        let Some((agent, path)) = self.session_log(homes, agent_name, session_id, folder)? else {
            return Ok(ChatInventory::default());
        };
        self.left = tail::READ_BUDGET;
        let log = self.track(&path, agent, Role::Session)?;
        let cut = log.cut;
        let mut inventory = log
            .inventory
            .as_ref()
            .map(InventoryParser::snapshot)
            .unwrap_or_default();
        inventory.log_found = true;
        inventory.truncated = cut;
        match agent {
            AgentKind::Claude => {
                let tasks = dawsha_agents::claude_tasks::read(&homes.claude_projects, session_id);
                if !tasks.is_empty() {
                    inventory.plan = tasks;
                }
                self.claude_helpers(&mut inventory, &path, session_id, true)?;
            }
            AgentKind::Codex => {
                let sessions = homes.codex.join("sessions");
                self.codex_helpers(&mut inventory, &sessions, session_id, now, true)?;
            }
        }
        self.resolve_pulls(&mut inventory, folder);
        inventory.generated_files = self.git_files(&path, folder, &inventory, now);
        inventory.files = dawsha_agents::inventory::merge_git_changes(
            &inventory.files,
            &inventory.generated_files,
        );
        Ok(inventory)
    }

    /// Git is asked only when a command or an edit ended since the last time, and at most every ten seconds.
    fn git_files(
        &mut self,
        path: &Path,
        folder: &str,
        inventory: &ChatInventory,
        now: Instant,
    ) -> Vec<GeneratedFile> {
        let event_at = inventory
            .command_windows
            .iter()
            .map(|window| window.ended_at_ms)
            .chain(inventory.commits.iter().map(|commit| commit.at_ms))
            .chain(
                inventory
                    .files
                    .iter()
                    .filter(|file| file.edits > 0)
                    .map(|file| file.last_at_ms),
            )
            .max()
            .unwrap_or(0);
        let key = format!("{}:{folder}", path.to_string_lossy());
        if let Some(git) = self.git.get(&key) {
            let waiting = now.saturating_duration_since(git.checked_at) < GIT_EVERY;
            if event_at <= git.event_at || waiting {
                return git.files.clone();
            }
        }
        if event_at <= 0 {
            return Vec::new();
        }
        self.stats.git_runs += 1;
        let files = crate::app::git_inventory::generated_files(
            folder,
            &inventory.command_windows,
            &inventory.commits,
        );
        let git = Git {
            checked_at: now,
            event_at,
            files: files.clone(),
        };
        self.git.insert(key, git);
        files
    }

    /// Turns number-only pull request commands into links with the repository's remote, asked for once per folder.
    fn resolve_pulls(&mut self, inventory: &mut ChatInventory, folder: &str) {
        for command in &inventory.pull_commands {
            let at = if command.cwd.is_empty() {
                folder
            } else {
                &command.cwd
            };
            let remote = self
                .remotes
                .entry(at.to_string())
                .or_insert_with(|| crate::app::git_inventory::origin_url(at));
            let named = remote.as_deref().and_then(|remote| {
                crate::app::git_inventory::pull_request_url(remote, &command.host, command.number)
            });
            // A worktree may be gone since; its number still names the only listed request that has it.
            let Some(url) = named.or_else(|| only_with(&inventory.pulls, command)) else {
                continue;
            };
            if let Some(existing) = inventory
                .pulls
                .iter_mut()
                .find(|pull| pull.url.eq_ignore_ascii_case(&url))
            {
                existing.state = merge_pull_state(&existing.state, &command.action);
                if !command.title.is_empty() {
                    existing.title.clone_from(&command.title);
                }
                existing.last_at_ms = existing.last_at_ms.max(command.at_ms);
            } else {
                inventory.pulls.push(PullRequest {
                    url,
                    title: command.title.clone(),
                    state: merge_pull_state("", &command.action),
                    last_at_ms: command.at_ms,
                });
            }
        }
        inventory
            .pulls
            .sort_by_key(|pull| std::cmp::Reverse(pull.last_at_ms));
        inventory.pulls.truncate(50);
    }
}
