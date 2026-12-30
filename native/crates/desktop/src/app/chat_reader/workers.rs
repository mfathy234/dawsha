//! Links non-interactive Codex and Claude runs to the sessions that started them, and reads what each is doing.

use super::{agent_of, ChatReader, Role};
use dawsha_agents::worker_logs::WorkerRow;
use dawsha_agents::workers::{
    claude_session_file_id, discover_session_logs_cached, find_session_log, match_sessions,
    AgentKind, HeadCache, LinkFile, LinkRecord, ProcessRecord, SessionCandidate,
};
use dawsha_sessions::SessionHomes;
use dawsha_winsafe::agent_processes::{
    nearest_agent, AgentKind as NativeAgent, ProcessSnapshot, WorkerProcess,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SCAN_EVERY: Duration = Duration::from_secs(10);
const SHOWN_MAX: usize = 40;

type Key = (&'static str, String);

#[derive(Debug, Default)]
pub(super) struct WorkerCache {
    scanned_at: Option<Instant>,
    heads: HeadCache,
    candidates: Vec<SessionCandidate>,
    seen: HashSet<String>,
    links: Option<LinkFile>,
    /// Printed ids already looked for.
    checked: HashSet<Key>,
    /// The process each worker was matched with while it ran.
    pids: HashMap<Key, u32>,
    found: HashMap<Key, SessionCandidate>,
}

fn agent_key(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Claude => "claude",
        AgentKind::Codex => "codex",
    }
}

fn from_native(agent: NativeAgent) -> AgentKind {
    match agent {
        NativeAgent::Claude => AgentKind::Claude,
        NativeAgent::Codex => AgentKind::Codex,
    }
}

fn millis(at: SystemTime) -> Option<i64> {
    i64::try_from(at.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

fn pid_folder(homes: &SessionHomes) -> Option<PathBuf> {
    Some(homes.claude_projects.parent()?.join("sessions"))
}

/// Claude processes that announced themselves, except the interactive ones.
fn pid_files(folder: &Path) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let pid = name.to_str()?.strip_suffix(".json")?.parse::<u32>().ok()?;
            let meta = entry.metadata().ok()?;
            if !meta.is_file() || meta.len() > 64 * 1024 {
                return None;
            }
            let text = std::fs::read_to_string(entry.path()).ok()?;
            let data = serde_json::from_str::<serde_json::Value>(&text).ok()?;
            let interactive = data.get("entrypoint").and_then(|v| v.as_str()) == Some("cli");
            (!interactive).then_some(pid)
        })
        .collect()
}

/// Who started a worker, from the ids it inherited. Its own session is never its parent.
fn parent_of(
    worker: &WorkerProcess,
    own_id: &str,
    snapshot: &ProcessSnapshot,
) -> Option<(AgentKind, String)> {
    let own = from_native(worker.agent);
    let mut options = [
        (AgentKind::Claude, worker.claude_id.as_deref()),
        (AgentKind::Codex, worker.codex_id.as_deref()),
    ]
    .into_iter()
    .filter_map(|(agent, id)| Some((agent, id?)))
    .filter(|(agent, id)| !(*agent == own && *id == own_id))
    .collect::<Vec<_>>();
    if options.len() > 1 {
        let wanted = nearest_agent(snapshot, worker)
            .map(from_native)
            .unwrap_or(match own {
                AgentKind::Claude => AgentKind::Codex,
                AgentKind::Codex => AgentKind::Claude,
            });
        options.retain(|(agent, _)| *agent == wanted);
    }
    options.first().map(|(agent, id)| (*agent, id.to_string()))
}

impl ChatReader {
    /// The workers the focused session started. Refreshes the links first, at most every ten seconds.
    pub fn workers(
        &mut self,
        homes: &SessionHomes,
        data_dir: &Path,
        agent_name: &str,
        session_id: &str,
        folder: &str,
        now: Instant,
    ) -> Result<Vec<WorkerRow>, String> {
        let Some((parent, _)) = agent_of(agent_name) else {
            return Ok(Vec::new());
        };
        let mut links = match self.workers.links.take() {
            Some(links) => links,
            None => LinkFile::load(data_dir)?,
        };
        let before = links.clone();
        let linked = self
            .scan(homes, &mut links, now)
            .and_then(|()| self.link_printed(homes, &mut links, agent_name, session_id, folder));
        let saved = if links == before {
            Ok(())
        } else {
            links.save(data_dir)
        };
        let rows = self.rows(homes, &links, parent, session_id);
        self.workers.links = Some(links);
        linked.and(saved)?;
        rows
    }

    /// Lists processes only when an agent process or a session log not seen before appeared.
    fn scan(
        &mut self,
        homes: &SessionHomes,
        links: &mut LinkFile,
        now: Instant,
    ) -> Result<(), String> {
        let due = self
            .workers
            .scanned_at
            .is_none_or(|at| now.saturating_duration_since(at) >= SCAN_EVERY);
        if !due {
            return Ok(());
        }
        self.workers.scanned_at = Some(now);
        self.workers.candidates = discover_session_logs_cached(
            &homes.claude_projects,
            &homes.codex.join("sessions"),
            SystemTime::now(),
            &mut self.workers.heads,
        );
        let keys = self
            .workers
            .candidates
            .iter()
            .map(|entry| format!("{}:{}", agent_key(entry.agent), entry.id))
            .chain(
                pid_folder(homes)
                    .map(|folder| pid_files(&folder))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|pid| format!("pid:{pid}")),
            )
            .collect::<Vec<_>>();
        if keys.iter().all(|key| self.workers.seen.contains(key)) {
            return Ok(());
        }
        self.stats.listings += 1;
        let list = self
            .list
            .unwrap_or(dawsha_winsafe::agent_processes::snapshot);
        let snapshot = list()?;
        self.link_processes(homes, &snapshot, links);
        self.workers.seen.extend(keys);
        Ok(())
    }

    /// One matching for both the links and the running state: Claude's pid file first, then folder and start time.
    fn link_processes(
        &mut self,
        homes: &SessionHomes,
        snapshot: &ProcessSnapshot,
        links: &mut LinkFile,
    ) {
        let pid_root = pid_folder(homes);
        let mut matched: Vec<(u32, SessionCandidate)> = Vec::new();
        let mut announced = HashSet::new();
        for process in &snapshot.workers {
            let (NativeAgent::Claude, Some(root)) = (process.agent, &pid_root) else {
                continue;
            };
            let path = root.join(format!("{}.json", process.pid));
            let Some(id) = claude_session_file_id(&path, root) else {
                continue;
            };
            announced.insert(process.pid);
            if let Some(candidate) = self.candidate(homes, AgentKind::Claude, &id) {
                matched.push((process.pid, candidate));
            }
        }
        let records = snapshot
            .workers
            .iter()
            .filter(|process| !announced.contains(&process.pid))
            .map(|process| {
                let agent = from_native(process.agent);
                // The reader returns only workers, so each gets the arguments that mark one.
                let flag = match agent {
                    AgentKind::Claude => "--print",
                    AgentKind::Codex => "exec",
                };
                ProcessRecord::new(process.pid, agent, vec![String::new(), flag.to_string()])
                    .with_location(process.cwd.clone(), process.started_at)
            })
            .collect::<Vec<_>>();
        let unused = self
            .workers
            .candidates
            .iter()
            .filter(|entry| !matched.iter().any(|(_, used)| used.id == entry.id))
            .cloned()
            .collect::<Vec<_>>();
        matched.extend(match_sessions(&records, &unused));
        for (pid, candidate) in matched {
            let Some(process) = snapshot.workers.iter().find(|process| process.pid == pid) else {
                continue;
            };
            self.workers
                .pids
                .insert((agent_key(candidate.agent), candidate.id.clone()), pid);
            let Some((parent, parent_id)) = parent_of(process, &candidate.id, snapshot) else {
                continue;
            };
            let record = millis(candidate.started).and_then(|started| {
                LinkRecord::new(candidate.agent, &candidate.id, parent, &parent_id, started)
            });
            if let Some(record) = record {
                links.push(record);
            }
        }
    }

    fn candidate(
        &mut self,
        homes: &SessionHomes,
        agent: AgentKind,
        id: &str,
    ) -> Option<SessionCandidate> {
        let listed = self
            .workers
            .candidates
            .iter()
            .find(|entry| entry.agent == agent && entry.id == id);
        if let Some(found) = listed {
            return Some(found.clone());
        }
        let key = (agent_key(agent), id.to_string());
        if let Some(found) = self.workers.found.get(&key) {
            return Some(found.clone());
        }
        let found = find_session_log(
            agent,
            id,
            &homes.claude_projects,
            &homes.codex.join("sessions"),
        )?;
        self.workers.found.insert(key, found.clone());
        Some(found)
    }

    /// Workers that already ended: ids the session's own command output printed.
    fn link_printed(
        &mut self,
        homes: &SessionHomes,
        links: &mut LinkFile,
        agent_name: &str,
        session_id: &str,
        folder: &str,
    ) -> Result<(), String> {
        let Some((parent, path)) = self.session_log(homes, agent_name, session_id, folder)? else {
            return Ok(());
        };
        self.left = super::tail::READ_BUDGET;
        let printed = self.track(&path, parent, Role::Session)?.printed.clone();
        for id in printed {
            for child in [AgentKind::Claude, AgentKind::Codex] {
                let known = links
                    .records()
                    .iter()
                    .any(|link| link.child_agent == child && link.child_id == id);
                let key = (agent_key(child), format!("{session_id}:{id}"));
                if known
                    || (child == parent && id == session_id)
                    || !self.workers.checked.insert(key)
                {
                    continue;
                }
                let Some(found) = self.candidate(homes, child, &id) else {
                    continue;
                };
                let record = millis(found.started)
                    .and_then(|started| LinkRecord::new(child, &id, parent, session_id, started));
                if let Some(record) = record {
                    links.push(record);
                }
            }
        }
        Ok(())
    }

    fn rows(
        &mut self,
        homes: &SessionHomes,
        links: &LinkFile,
        parent: AgentKind,
        session_id: &str,
    ) -> Result<Vec<WorkerRow>, String> {
        let mine = links
            .records()
            .iter()
            .rev()
            .filter(|link| link.parent_agent == parent && link.parent_id == session_id)
            .take(SHOWN_MAX)
            .cloned()
            .collect::<Vec<_>>();
        let mut rows = Vec::new();
        for link in mine.iter().rev() {
            let Some(session) = self.candidate(homes, link.child_agent, &link.child_id) else {
                continue;
            };
            let alive = self
                .workers
                .pids
                .get(&(agent_key(link.child_agent), link.child_id.clone()))
                .is_some_and(|pid| {
                    dawsha_winsafe::liveness(*pid) != dawsha_winsafe::Liveness::Dead
                });
            let started = millis(session.started)
                .ok_or_else(|| "A worker start time could not be read.".to_string())?;
            self.left = super::tail::READ_BUDGET;
            let found = (
                link.child_agent,
                session.path.clone(),
                Some(session.cwd.clone()),
            );
            self.found_log(&link.child_id, found);
            let log = self.track(&session.path, link.child_agent, Role::Worker)?;
            if let Some(parser) = &log.row {
                rows.push(parser.row(&link.child_id, &session.cwd, started, alive));
            }
        }
        rows.sort_by_key(|row| row.started_at_ms);
        distinct_titles(&mut rows);
        Ok(rows)
    }
}

/// Adds the start time, then a number, only to workers whose rows would read the same.
fn distinct_titles(rows: &mut [WorkerRow]) {
    let clock = |at: i64| {
        chrono::DateTime::from_timestamp_millis(at)
            .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
            .unwrap_or_default()
    };
    let repeated = |rows: &[WorkerRow], index: usize| {
        rows.iter()
            .filter(|row| row.agent == rows[index].agent && row.title == rows[index].title)
            .count()
            > 1
    };
    let timed = (0..rows.len())
        .filter(|index| repeated(rows, *index))
        .collect::<Vec<_>>();
    for index in timed {
        rows[index].title = format!(
            "{} · {}",
            rows[index].title,
            clock(rows[index].started_at_ms)
        );
    }
    let numbered = (0..rows.len())
        .filter(|index| repeated(rows, *index))
        .map(|index| {
            let number = rows[..=index]
                .iter()
                .filter(|row| row.agent == rows[index].agent && row.title == rows[index].title)
                .count();
            (index, number)
        })
        .collect::<Vec<_>>();
    for (index, number) in numbered {
        rows[index].title = format!("{} · {number}", rows[index].title);
    }
}
