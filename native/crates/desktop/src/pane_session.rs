//! Which agent session each agent pane runs. Claude Code is matched by its process id and session files, Codex and
//! Antigravity by folder and start time, the way Dawsha 1 matches them. A pane with no match gets no session:
//! nothing is guessed.

use crate::pane::{Kind, Pane};
use dawsha_agents::agy;
use dawsha_agents::codex;
use dawsha_agents::scan::{agy_home, codex_home, list_files, read_range};
use dawsha_core::ids::SessionId;
use dawsha_winsafe::process_tree::ProcessEntry;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// A Claude process that started this close to a pane's launch is that pane's process.
const PID_START_TOLERANCE_MS: i64 = 30_000;
/// A session that began this long before a pane launched can still be the pane's.
const FALLBACK_GRACE_MS: i64 = 5_000;
/// Codex and Antigravity sessions last written longer ago than this are not matched.
const RECENT_MS: i64 = 3 * 24 * 60 * 60 * 1000;
/// Antigravity conversations considered, newest first.
const HISTORY_LIMIT: usize = 200;
/// How much of a Codex rollout is read to find its first line.
const META_LINE_BYTES: u64 = 512 * 1024;
/// How deep the Codex sessions folder is searched (`sessions/YYYY/MM/DD`).
const CODEX_DEPTH: u32 = 3;
/// Windows file times (100 ns ticks since 1601) above this are read as ticks, not Unix milliseconds.
const FILETIME_MIN_TICKS: u64 = 1_000_000_000_000_000;
const FILETIME_EPOCH_OFFSET_MS: i64 = 11_644_473_600_000;
const UNIX_MS_MIN: u64 = 1_000_000_000_000;
const UNIX_MS_MAX: u64 = 100_000_000_000_000;

/// A pane that may run an agent session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub id: SessionId,
    pub kind: Kind,
    /// The folder the pane was started in.
    pub cwd: String,
    /// The pane's process id; 0 when unknown.
    pub pid: u32,
    /// When the pane's program started, Unix milliseconds.
    pub started_at: i64,
    /// The session this pane was matched to before, kept until a new match replaces it.
    pub session: Option<String>,
}

/// A Claude Code session file (`sessions/<pid>.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeFile {
    pub pid: u32,
    pub session_id: String,
    pub cwd: String,
    pub started_at: Option<i64>,
    pub updated_at: Option<i64>,
    /// When the process started, from its `procStart` ticks, in Unix milliseconds.
    pub proc_start: Option<i64>,
    /// False for sessions Claude Code started as something other than an interactive terminal session.
    pub interactive: bool,
}

/// A Codex rollout or an Antigravity conversation: its id, folder, start time and whether it ran on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rollout {
    pub id: String,
    pub cwd: String,
    pub started_at: i64,
    pub headless: bool,
}

/// Where the agents keep their session files.
pub struct Homes {
    pub claude_sessions: Option<PathBuf>,
    pub codex: Option<PathBuf>,
    pub agy: Option<PathBuf>,
}

impl Homes {
    /// The folders from the environment, the same way Dawsha 1 finds them.
    pub fn from_env() -> Self {
        Self {
            claude_sessions: claude_sessions_dir(),
            codex: codex_home(),
            agy: agy_home(),
        }
    }
}

/// Claude Code's sessions folder: `DAWSHA_SESSIONS_DIR`, else `%USERPROFILE%\.claude\sessions`.
pub fn claude_sessions_dir() -> Option<PathBuf> {
    std::env::var_os("DAWSHA_SESSIONS_DIR")
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".claude").join("sessions")))
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// The panes that can run an agent session now: agent panes whose program is still running and whose start is known.
pub fn terms_of(panes: &[Pane]) -> Vec<Term> {
    panes
        .iter()
        .filter(|pane| !pane.ended() && pane.kind.agent().is_some())
        .filter_map(|pane| {
            let launch = pane.launch.as_ref()?;
            Some(Term {
                id: pane.snapshot.session,
                kind: pane.kind,
                cwd: launch.cwd.clone(),
                pid: launch.pid,
                started_at: i64::try_from(launch.started_at).ok()?,
                session: pane.agent_session.clone(),
            })
        })
        .collect()
}

/// The session each term runs, for the terms that have a match now. A term without a match is left out and keeps
/// whatever session it had.
pub fn resolve(terms: &[Term], homes: &Homes, now_ms: i64) -> Vec<(SessionId, String)> {
    let of_kind =
        |kind: Kind| -> Vec<Term> { terms.iter().filter(|t| t.kind == kind).cloned().collect() };
    let claude_files = homes
        .claude_sessions
        .as_deref()
        .map(read_claude_files)
        .unwrap_or_default();
    let claude_terms = of_kind(Kind::Claude);
    let direct = |term: &Term| {
        claude_files
            .iter()
            .any(|file| file.pid == term.pid && pid_hit_is_valid(file, term))
    };
    let mut processes: Option<Vec<ProcessEntry>> = None;
    let claude_files = if claude_terms.iter().all(direct) {
        claude_files
    } else {
        with_owners(&claude_terms, claude_files.clone(), listed(&mut processes))
    };
    let mut found = match_claude(&claude_terms, &claude_files);
    let mut cache = std::mem::take(&mut *shared_cache().lock().unwrap_or_else(|e| e.into_inner()));
    if let Some(home) = homes.codex.as_deref() {
        let rollouts = read_codex_rollouts(home, now_ms, &mut cache);
        let codex_terms = of_kind(Kind::Codex);
        let holders = holders_of(&codex_terms, &rollouts, &cache);
        let (codex_terms, rollouts) = if holders.is_empty() {
            (codex_terms, rollouts)
        } else {
            with_holders(codex_terms, rollouts, &holders, listed(&mut processes))
        };
        found.extend(match_rollouts(&codex_terms, &rollouts));
    }
    if let Some(home) = homes.agy.as_deref() {
        let rollouts = read_agy_rollouts(home, now_ms, &mut cache);
        found.extend(match_rollouts(&of_kind(Kind::Antigravity), &rollouts));
    }
    *shared_cache().lock().unwrap_or_else(|e| e.into_inner()) = cache;
    found.into_iter().collect()
}

/// The running processes, listed once per match and only when something needs them.
fn listed(processes: &mut Option<Vec<ProcessEntry>>) -> &[ProcessEntry] {
    processes
        .get_or_insert_with(|| dawsha_winsafe::process_tree::process_snapshot().unwrap_or_default())
        .as_slice()
}

/// How many logs one match asks Windows about, newest first.
const HOLDERS_ASKED: usize = 4;

/// Who holds the Codex logs that began since the oldest open pane did. A log keeps the holder it was first seen with, so
/// each one costs one question.
fn holders_of(
    terms: &[Term],
    rollouts: &[Rollout],
    paths: &RolloutCache,
) -> HashMap<String, Vec<u32>> {
    static KNOWN: OnceLock<Mutex<HashMap<String, Vec<u32>>>> = OnceLock::new();
    let Some(oldest) = terms.iter().map(|term| term.started_at).min() else {
        return HashMap::new();
    };
    let mut recent: Vec<&Rollout> = rollouts
        .iter()
        .filter(|one| !one.headless && one.started_at >= oldest - FALLBACK_GRACE_MS)
        .collect();
    recent.sort_by_key(|one| std::cmp::Reverse(one.started_at));
    let known = KNOWN.get_or_init(|| Mutex::new(HashMap::new()));
    let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
    known.retain(|id, _| recent.iter().any(|one| &one.id == id));
    let unknown = recent.iter().filter(|one| !known.contains_key(&one.id));
    let asked: Vec<(String, Vec<u32>)> = unknown
        .take(HOLDERS_ASKED)
        .filter_map(|one| {
            let (path, _) = paths
                .iter()
                .find(|(_, kept)| kept.as_ref().is_ok_and(|kept| kept.id == one.id))?;
            let pids = dawsha_winsafe::file_holders(path)?;
            (!pids.is_empty()).then(|| (one.id.clone(), pids))
        })
        .collect();
    known.extend(asked);
    known.clone()
}

/// Gives each pane the newest Codex log its own process holds open. A log another program holds is left out, and a pane
/// that kept a log now known to be another pane's gives it up.
pub fn with_holders(
    terms: Vec<Term>,
    rollouts: Vec<Rollout>,
    holders: &HashMap<String, Vec<u32>>,
    processes: &[ProcessEntry],
) -> (Vec<Term>, Vec<Rollout>) {
    let by_pid: HashMap<u32, &ProcessEntry> = processes.iter().map(|p| (p.pid, p)).collect();
    let owner = |id: &str| -> Option<SessionId> {
        holders.get(id)?.iter().find_map(|pid| {
            std::iter::once(*pid)
                .chain(parents(&by_pid, *pid))
                .find_map(|pid| terms.iter().find(|term| pid != 0 && term.pid == pid))
                .map(|term| term.id)
        })
    };
    let owned: HashMap<&str, SessionId> = rollouts
        .iter()
        .filter_map(|one| Some((one.id.as_str(), owner(&one.id)?)))
        .collect();
    let settled = terms
        .iter()
        .map(|term| {
            let own = rollouts
                .iter()
                .filter(|one| !one.headless && owned.get(one.id.as_str()) == Some(&term.id))
                .max_by_key(|one| one.started_at)
                .map(|one| one.id.clone());
            let kept = term
                .session
                .clone()
                .filter(|id| owned.get(id.as_str()).is_none_or(|of| *of == term.id));
            Term {
                session: own.or(kept),
                ..term.clone()
            }
        })
        .collect();
    let all_known = terms.iter().all(|term| term.pid != 0);
    let foreign = |one: &Rollout| {
        let running = holders
            .get(&one.id)
            .is_some_and(|pids| pids.iter().any(|pid| by_pid.contains_key(pid)));
        all_known && running && !owned.contains_key(one.id.as_str())
    };
    let left = rollouts
        .iter()
        .filter(|one| !foreign(one))
        .cloned()
        .collect();
    (settled, left)
}

/// How many processes may stand between a pane's program and the Claude it started.
const STARTERS_MAX: usize = 32;

/// Claude often runs behind a small starter program, so its session file names a process below the pane's own. Such a
/// file is given to the pane it descends from, and one that belongs to no pane at all is left out.
pub fn with_owners(
    terms: &[Term],
    files: Vec<ClaudeFile>,
    processes: &[ProcessEntry],
) -> Vec<ClaudeFile> {
    let by_pid: HashMap<u32, &ProcessEntry> = processes.iter().map(|p| (p.pid, p)).collect();
    let all_known = terms.iter().all(|term| term.pid != 0);
    let is_term = |pid: u32| pid != 0 && terms.iter().any(|term| term.pid == pid);
    let taken: HashSet<u32> = files
        .iter()
        .map(|file| file.pid)
        .filter(|pid| is_term(*pid))
        .collect();
    let placed: Vec<(ClaudeFile, Option<(u32, usize)>)> = files
        .into_iter()
        .filter_map(|file| {
            if is_term(file.pid) {
                return Some((file, None));
            }
            let above = parents(&by_pid, file.pid);
            let owner = above.iter().position(|pid| is_term(*pid));
            // A process Windows did not list may still be the pane's.
            let foreign = owner.is_none() && all_known && by_pid.contains_key(&file.pid);
            (!foreign).then(|| {
                let owner = owner.map(|depth| (above[depth], depth));
                (file, owner)
            })
        })
        .collect();
    let nearest = |pid: u32| {
        placed
            .iter()
            .filter(|(file, _)| file.interactive)
            .filter_map(|(file, owner)| owner.map(|(of, depth)| (of, depth, file.pid)))
            .filter(|(of, ..)| *of == pid)
            .min_by_key(|(_, depth, file)| (*depth, *file))
            .map(|(.., file)| file)
    };
    placed
        .iter()
        .filter_map(|(file, owner)| match owner {
            None => Some(file.clone()),
            Some((of, _)) if !taken.contains(of) && nearest(*of) == Some(file.pid) => {
                Some(ClaudeFile {
                    pid: *of,
                    proc_start: None,
                    ..file.clone()
                })
            }
            Some(_) => None,
        })
        .collect()
}

/// The running processes above `pid`, nearest first. A parent younger than its child is another process that got the
/// same number.
fn parents(by_pid: &HashMap<u32, &ProcessEntry>, pid: u32) -> Vec<u32> {
    let mut above = Vec::new();
    let mut at = by_pid.get(&pid);
    while let Some(entry) = at.filter(|_| above.len() < STARTERS_MAX) {
        let parent = by_pid.get(&entry.parent_pid).filter(|parent| {
            parent.pid != entry.pid
                && match (parent.created, entry.created) {
                    (Some(parent), Some(child)) => parent <= child,
                    _ => true,
                }
        });
        above.extend(parent.map(|parent| parent.pid));
        at = parent;
    }
    above
}

/// Matches Claude panes: the session file of the pane's process first, then a session in the same folder that began
/// around the pane's start, each file used once.
pub fn match_claude(terms: &[Term], files: &[ClaudeFile]) -> HashMap<SessionId, String> {
    let mut result = HashMap::new();
    let mut claimed: HashSet<String> = HashSet::new();
    for term in terms {
        let Some(hit) = files
            .iter()
            .find(|file| term.pid != 0 && file.pid == term.pid)
        else {
            continue;
        };
        claimed.insert(hit.session_id.clone());
        if pid_hit_is_valid(hit, term) {
            result.insert(term.id, hit.session_id.clone());
        }
    }
    let mut pending: Vec<&Term> = terms
        .iter()
        .filter(|term| !result.contains_key(&term.id))
        .collect();
    pending.sort_by_key(|term| term.started_at);
    for term in pending {
        let best = files
            .iter()
            .filter(|file| {
                file.interactive
                    && !claimed.contains(&file.session_id)
                    && codex::same_folder(&file.cwd, &term.cwd)
                    && session_time(file) >= term.started_at - FALLBACK_GRACE_MS
            })
            .min_by_key(|file| (session_time(file) - term.started_at).abs());
        if let Some(file) = best {
            result.insert(term.id, file.session_id.clone());
            claimed.insert(file.session_id.clone());
        }
    }
    result
}

fn pid_hit_is_valid(file: &ClaudeFile, term: &Term) -> bool {
    if let Some(started) = file.proc_start {
        return (started - term.started_at).abs() <= PID_START_TOLERANCE_MS;
    }
    let seen = file.updated_at.or(file.started_at);
    seen.is_some_and(|seen| seen >= term.started_at - FALLBACK_GRACE_MS)
}

fn session_time(file: &ClaudeFile) -> i64 {
    file.started_at.or(file.updated_at).unwrap_or(0)
}

/// Matches Codex or Antigravity panes. A pane keeps the session it had. A pane without one takes a session only when it
/// is the only such pane in its folder and only one new interactive session is in that folder too.
pub fn match_rollouts(terms: &[Term], rollouts: &[Rollout]) -> HashMap<SessionId, String> {
    let mut result = HashMap::new();
    let mut claimed: HashSet<String> = HashSet::new();
    for term in terms {
        let Some(known) = term.session.as_ref() else {
            continue;
        };
        claimed.insert(known.clone());
        if rollouts.iter().any(|r| &r.id == known && !r.headless) {
            result.insert(term.id, known.clone());
        }
    }
    let pending: Vec<&Term> = terms.iter().filter(|t| t.session.is_none()).collect();
    for term in &pending {
        let same_folder_panes = pending
            .iter()
            .filter(|other| codex::same_folder(&other.cwd, &term.cwd))
            .count();
        if same_folder_panes != 1 {
            continue;
        }
        let candidates: Vec<&Rollout> = rollouts
            .iter()
            .filter(|r| {
                !r.headless
                    && !claimed.contains(&r.id)
                    && codex::same_folder(&r.cwd, &term.cwd)
                    && r.started_at >= term.started_at - FALLBACK_GRACE_MS
            })
            .collect();
        if let [only] = candidates.as_slice() {
            result.insert(term.id, only.id.clone());
            claimed.insert(only.id.clone());
        }
    }
    result
}

/// Reads every Claude Code session file in `dir`. A file that does not parse is skipped.
pub fn read_claude_files(dir: &Path) -> Vec<ClaudeFile> {
    read_claude_files_with(dir, |pid| {
        dawsha_winsafe::liveness(pid) != dawsha_winsafe::Liveness::Dead
    })
}

/// Reads the session files whose process `running` says is still there. As in Dawsha 1,
/// files of exited processes are ignored, and a process Windows will not let us inspect counts as
/// running.
pub fn read_claude_files_with(dir: &Path, running: impl Fn(u32) -> bool) -> Vec<ClaudeFile> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut known = known_files().lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = HashSet::new();
    let files = entries
        .flatten()
        .map(|entry| (entry.path(), entry.metadata()))
        .filter(|(path, _)| path.extension().and_then(|e| e.to_str()) == Some("json"))
        .filter_map(|(path, data)| {
            seen.insert(path.clone());
            let data = data.ok()?;
            let stamp = (data.len(), data.modified().ok()?);
            if let Some((_, file)) = known.get(&path).filter(|(at, _)| *at == stamp) {
                return file.clone();
            }
            let file = parse_claude_file(&fs::read_to_string(&path).ok()?);
            // A link says nothing about when the file behind it changed.
            if data.is_file() {
                known.insert(path, (stamp, file.clone()));
            }
            file
        })
        .filter(|file| running(file.pid))
        .collect();
    known.retain(|path, _| path.parent() != Some(dir) || seen.contains(path));
    files
}

type KnownFiles = HashMap<PathBuf, ((u64, SystemTime), Option<ClaudeFile>)>;

/// What each Claude Code session file said at the size and time it had then. They pile up by the hundred and hardly
/// ever change, so a scan opens only the ones that did.
fn known_files() -> &'static Mutex<KnownFiles> {
    static KNOWN: OnceLock<Mutex<KnownFiles>> = OnceLock::new();
    KNOWN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Parses one Claude Code session file; None when it lacks a pid or a folder.
pub fn parse_claude_file(text: &str) -> Option<ClaudeFile> {
    let raw: Value = serde_json::from_str(text).ok()?;
    let pid = u32::try_from(raw.get("pid")?.as_u64()?).ok()?;
    let cwd = raw.get("cwd")?.as_str()?.to_string();
    let session_id = raw
        .get("sessionId")
        .and_then(Value::as_str)
        .map_or_else(|| pid.to_string(), str::to_string);
    let kind = raw.get("kind").and_then(Value::as_str);
    Some(ClaudeFile {
        pid,
        session_id,
        cwd,
        started_at: raw.get("startedAt").and_then(millis),
        updated_at: raw.get("updatedAt").and_then(millis),
        proc_start: raw.get("procStart").and_then(proc_start_ms),
        interactive: kind.is_none() || kind == Some("interactive"),
    })
}

fn millis(value: &Value) -> Option<i64> {
    value.as_f64().filter(|n| n.is_finite()).map(|n| n as i64)
}

/// The process start time from `procStart`, a number or a digit string of Windows ticks or Unix milliseconds.
fn proc_start_ms(value: &Value) -> Option<i64> {
    let ticks = match value {
        Value::Number(n) => n.as_u64().filter(|t| *t > 0)?,
        Value::String(s) => {
            let text = s.trim();
            if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            text.parse::<u64>().ok()?
        }
        _ => return None,
    };
    if ticks > FILETIME_MIN_TICKS {
        i64::try_from(ticks / 10_000)
            .ok()?
            .checked_sub(FILETIME_EPOCH_OFFSET_MS)
    } else if (UNIX_MS_MIN..=UNIX_MS_MAX).contains(&ticks) {
        i64::try_from(ticks).ok()
    } else {
        None
    }
}

/// What each log's start said. A start that said nothing is kept with the log's size then: it is read again only while
/// a longer log could still say more.
pub type RolloutCache = HashMap<PathBuf, Result<Rollout, u64>>;

fn remembered(cache: &RolloutCache, path: &Path, size: u64) -> Option<Option<Rollout>> {
    match cache.get(path)? {
        Ok(rollout) => Some(Some(rollout.clone())),
        Err(at) if *at == size || *at >= META_LINE_BYTES => Some(None),
        Err(_) => None,
    }
}

/// Rollout facts that never change once written, kept between two scans so a 2-second scan does not reopen every file.
fn shared_cache() -> &'static Mutex<RolloutCache> {
    static CACHE: OnceLock<Mutex<RolloutCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn recent(modified: SystemTime, now_ms: i64) -> bool {
    let modified_ms = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0);
    now_ms - modified_ms <= RECENT_MS
}

/// The Codex rollouts written in the last three days, in their folder's first line order.
pub fn read_codex_rollouts(home: &Path, now_ms: i64, cache: &mut RolloutCache) -> Vec<Rollout> {
    let files = list_files(&home.join("sessions"), CODEX_DEPTH, |name| {
        codex::rollout_id(name).is_some()
    });
    let mut seen = HashSet::new();
    let rollouts: Vec<Rollout> = files
        .into_iter()
        .filter(|(_, modified, _)| recent(*modified, now_ms))
        .filter_map(|(path, _, size)| {
            seen.insert(path.clone());
            if let Some(known) = remembered(cache, &path, size) {
                return known;
            }
            let head = read_range(&path, 0, META_LINE_BYTES.min(size)).ok()?;
            let rollout = head.lines().next().and_then(codex_rollout);
            cache.insert(path, rollout.clone().ok_or(size));
            rollout
        })
        .collect();
    // The other agent's logs are in here too, and are not this pass's to forget.
    cache.retain(|path, _| !path.starts_with(home) || seen.contains(path));
    rollouts
}

fn codex_rollout(first_line: &str) -> Option<Rollout> {
    let meta = codex::parse_meta(first_line)?;
    let raw: Value = serde_json::from_str(first_line).ok()?;
    let started = raw.get("payload")?.get("timestamp")?.as_str()?;
    let started_at = chrono::DateTime::parse_from_rfc3339(started)
        .ok()?
        .timestamp_millis();
    Some(Rollout {
        id: meta.session_id,
        cwd: meta.cwd,
        started_at,
        headless: meta.headless || meta.subagent,
    })
}

/// The Antigravity conversations in the last `HISTORY_LIMIT` history entries whose transcript was written recently.
pub fn read_agy_rollouts(home: &Path, now_ms: i64, cache: &mut RolloutCache) -> Vec<Rollout> {
    let Ok(text) = fs::read_to_string(home.join("history.jsonl")) else {
        return Vec::new();
    };
    let entries = agy::parse_history(&text);
    let start = entries.len().saturating_sub(HISTORY_LIMIT);
    let mut seen = HashSet::new();
    let rollouts: Vec<Rollout> = entries[start..]
        .iter()
        .filter_map(|entry| {
            let path = home
                .join("brain")
                .join(&entry.conversation_id)
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            seen.insert(path.clone());
            if let Some(Ok(known)) = cache.get(&path) {
                return Some(known.clone());
            }
            let rollout = agy_rollout(&path, entry, now_ms)?;
            cache.insert(path, Ok(rollout.clone()));
            Some(rollout)
        })
        .collect();
    cache.retain(|path, _| !path.starts_with(home) || seen.contains(path));
    rollouts
}

fn agy_rollout(path: &Path, entry: &agy::HistoryEntry, now_ms: i64) -> Option<Rollout> {
    let metadata = fs::metadata(path).ok().filter(|m| m.is_file())?;
    let modified = metadata.modified().ok()?;
    if !recent(modified, now_ms) {
        return None;
    }
    let size = metadata.len();
    let head = read_range(path, 0, size.min(META_LINE_BYTES)).ok()?;
    let first: Option<Value> = head
        .lines()
        .find_map(|line| serde_json::from_str::<Value>(line).ok());
    let headless = first.as_ref().is_some_and(|record| {
        let user = record.get("type").and_then(Value::as_str) == Some("USER_INPUT");
        let explicit = record.get("source").and_then(Value::as_str) == Some("USER_EXPLICIT");
        !(user && explicit)
    });
    let started_at = first
        .as_ref()
        .and_then(|record| record.get("created_at"))
        .and_then(Value::as_str)
        .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .map(|at| at.timestamp_millis())
        .or_else(|| {
            metadata
                .created()
                .ok()
                .and_then(|c| c.duration_since(SystemTime::UNIX_EPOCH).ok())
                .and_then(|d| i64::try_from(d.as_millis()).ok())
        })?;
    Some(Rollout {
        id: entry.conversation_id.clone(),
        cwd: entry.workspace.clone(),
        started_at,
        headless,
    })
}
