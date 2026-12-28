//! Finds the session files of each agent under its home folder, and reads a file line by line.
use crate::agent::Agent;
use crate::fields::record;
use crate::parse::{UsageFile, UsageParser};
use crate::report::UsageSource;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The folders the agents keep their sessions in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Homes {
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub agy: PathBuf,
}

impl Homes {
    /// The folders as the app finds them: `DAWSHA_CLAUDE_HOME`, `DAWSHA_CODEX_HOME` and `DAWSHA_AGY_HOME` when set, else folders under the user's home.
    pub fn from_env() -> Homes {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_default();
        Homes {
            claude: env_path("DAWSHA_CLAUDE_HOME").unwrap_or_else(|| home.join(".claude")),
            codex: env_path("DAWSHA_CODEX_HOME").unwrap_or_else(|| home.join(".codex")),
            agy: env_path("DAWSHA_AGY_HOME")
                .unwrap_or_else(|| home.join(".gemini").join("antigravity-cli")),
        }
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// A session file that may hold usage in the range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub agent: Agent,
    pub path: PathBuf,
    pub mtime_ms: i64,
    pub size: u64,
    pub cwd: Option<String>,
    pub session_id: Option<String>,
}

/// The session files one agent has, and whether its folder exists at all.
struct Listing {
    found: bool,
    list: Vec<Candidate>,
}

/// The result of looking at every agent: the usage read from each file, and how each agent's folder looked.
pub struct UsageScan {
    pub files: Vec<UsageFile>,
    pub sources: Vec<UsageSource>,
}

fn modified_ms(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

/// The modified time in milliseconds and the size of a regular file; None for anything else.
pub fn stat_of(path: &Path) -> Option<(i64, u64)> {
    let info = fs::metadata(path).ok()?;
    if !info.is_file() {
        return None;
    }
    Some((modified_ms(info.modified().ok()?), info.len()))
}

fn push_if_recent(
    list: &mut Vec<Candidate>,
    agent: Agent,
    path: PathBuf,
    since: i64,
    cwd: Option<String>,
    session_id: Option<String>,
) {
    let Some((mtime_ms, size)) = stat_of(&path) else {
        return;
    };
    if mtime_ms >= since {
        list.push(Candidate {
            agent,
            path,
            mtime_ms,
            size,
            cwd,
            session_id,
        });
    }
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

/// A Claude Code session file: a session id and `.jsonl`.
pub fn is_session_file(name: &str) -> bool {
    name.strip_suffix(".jsonl").is_some_and(is_uuid)
}

/// A Codex rollout file: `rollout-` and something, then `-` and the session id, then `.jsonl`.
pub fn is_rollout_file(name: &str) -> bool {
    let Some(rest) = name
        .strip_prefix("rollout-")
        .and_then(|text| text.strip_suffix(".jsonl"))
    else {
        return false;
    };
    let Some(split) = rest.len().checked_sub(36).filter(|split| *split >= 1) else {
        return false;
    };
    rest.get(split..).is_some_and(is_uuid) && rest.get(split - 1..split) == Some("-")
}

/// The logs of a session's helpers, which Claude Code keeps in a `subagents` folder beside the session.
fn list_helpers(dir: &Path, depth: u32, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth < 2 {
            list_helpers(&entry.path(), depth + 1, found);
        } else if kind.is_file() && entry.file_name().to_str().is_some_and(is_helper_file) {
            found.push(entry.path());
        }
    }
}

fn is_helper_file(name: &str) -> bool {
    name.starts_with("agent-") && name.ends_with(".jsonl")
}

/// Whether a log belongs to a Claude helper.
pub fn is_helper_path(path: &Path) -> bool {
    let named = path.file_name().and_then(|name| name.to_str());
    named.is_some_and(is_helper_file)
        && path
            .components()
            .any(|part| part.as_os_str() == "subagents")
}

fn claude_candidates(projects_dir: &Path, since: i64) -> Listing {
    let Ok(slugs) = fs::read_dir(projects_dir) else {
        return Listing {
            found: false,
            list: Vec::new(),
        };
    };
    let mut list = Vec::new();
    for slug in slugs.flatten() {
        let Ok(names) = fs::read_dir(slug.path()) else {
            continue;
        };
        for entry in names.flatten() {
            let name = entry.file_name();
            if name.to_str().is_some_and(is_session_file) {
                push_if_recent(&mut list, Agent::Claude, entry.path(), since, None, None);
            } else if name.to_str().is_some_and(is_uuid) {
                let mut helpers = Vec::new();
                list_helpers(&entry.path().join("subagents"), 0, &mut helpers);
                for path in helpers {
                    push_if_recent(&mut list, Agent::Claude, path, since, None, None);
                }
            }
        }
    }
    Listing { found: true, list }
}

fn list_rollouts(dir: &Path, depth: u32, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() && depth < 3 {
            list_rollouts(&path, depth + 1, found);
        } else if kind.is_file() && entry.file_name().to_str().is_some_and(is_rollout_file) {
            found.push(path);
        }
    }
}

fn codex_candidates(home: &Path, since: i64) -> Listing {
    let root = home.join("sessions");
    if fs::read_dir(&root).is_err() {
        return Listing {
            found: false,
            list: Vec::new(),
        };
    }
    let mut paths = Vec::new();
    list_rollouts(&root, 0, &mut paths);
    let mut list = Vec::new();
    for path in paths {
        push_if_recent(&mut list, Agent::Codex, path, since, None, None);
    }
    Listing { found: true, list }
}

fn is_conversation_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

/// The conversations `history.jsonl` names with their workspace, the last record of each one winning.
pub fn parse_agy_history(text: &str) -> Vec<(String, String)> {
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    for line in text.split('\n').filter(|line| line.starts_with('{')) {
        let Some(value) = record(line) else { continue };
        let id = value
            .get("conversationId")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty());
        let workspace = value
            .get("workspace")
            .and_then(Value::as_str)
            .filter(|item| !item.is_empty());
        if let (Some(id), Some(workspace)) = (id, workspace) {
            if is_conversation_id(id) {
                found.insert(id.to_string(), workspace.to_string());
            }
        }
    }
    found.into_iter().collect()
}

/// Where Antigravity keeps the transcript of one conversation.
pub fn agy_transcript(home: &Path, id: &str) -> PathBuf {
    home.join("brain")
        .join(id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl")
}

fn agy_candidates(home: &Path, since: i64) -> Listing {
    let Ok(bytes) = fs::read(home.join("history.jsonl")) else {
        return Listing {
            found: false,
            list: Vec::new(),
        };
    };
    let history = String::from_utf8_lossy(&bytes);
    let mut list = Vec::new();
    for (id, workspace) in parse_agy_history(&history) {
        let path = agy_transcript(home, &id);
        push_if_recent(
            &mut list,
            Agent::Agy,
            path,
            since,
            Some(workspace),
            Some(id),
        );
    }
    Listing { found: true, list }
}

/// The Claude Code and Codex session files changed since `since`; the CSV export reads these.
pub fn usage_candidates(homes: &Homes, since: i64) -> Vec<Candidate> {
    let mut all = claude_candidates(&homes.claude.join("projects"), since).list;
    all.extend(codex_candidates(&homes.codex, since).list);
    all
}

/// Looks at every agent's session files changed since `since`, reading each one through `parse` (which may use a cache).
pub fn scan_usage(
    homes: &Homes,
    since: i64,
    mut parse: impl FnMut(&Candidate) -> Option<UsageFile>,
) -> UsageScan {
    let listings = [
        (
            Agent::Claude,
            claude_candidates(&homes.claude.join("projects"), since),
        ),
        (Agent::Codex, codex_candidates(&homes.codex, since)),
        (Agent::Agy, agy_candidates(&homes.agy, since)),
    ];
    let mut files = Vec::new();
    let mut sources = Vec::new();
    for (agent, listing) in &listings {
        sources.push(UsageSource {
            agent: *agent,
            found: listing.found,
            files: listing.list.len(),
        });
        files.extend(listing.list.iter().filter_map(&mut parse));
    }
    crate::charge::count_once(&mut files);
    UsageScan { files, sources }
}

/// Calls `each` with every line of a file, without its line end. Bytes that are not text become replacement characters.
pub fn read_lines(path: &Path, mut each: impl FnMut(&str)) -> io::Result<()> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        if reader.read_until(b'\n', &mut buffer)? == 0 {
            return Ok(());
        }
        if buffer.last() == Some(&b'\n') {
            buffer.pop();
        }
        if buffer.last() == Some(&b'\r') {
            buffer.pop();
        }
        each(&String::from_utf8_lossy(&buffer));
    }
}

/// The usage a candidate file holds; None when the file cannot be read.
pub fn parse_usage_file(candidate: &Candidate) -> Option<UsageFile> {
    let mut parser = UsageParser::for_agent(candidate.agent);
    read_lines(&candidate.path, |line| parser.push(line)).ok()?;
    let mut file = parser.finish();
    file.session_id = file.session_id.or_else(|| candidate.session_id.clone());
    file.cwd = file.cwd.or_else(|| candidate.cwd.clone());
    file.helper |= is_helper_path(&candidate.path);
    Some(file)
}
