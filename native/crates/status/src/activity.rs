//! Busy and idle tab status, the process tree under a terminal root, and which session wrote which file lines.

use crate::ObservedStatus;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::LazyLock;

const MAX_RECORDS: usize = 4096;
const MAX_PER_ROOT: usize = 128;
const ROOT_START_TOLERANCE_MS: f64 = 60_000.0;
const NAME_MAX: usize = 120;
const TASK_CHARS: usize = 120;

static PS_ROW: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^\s*(\d+)\s+(\d+)\s+(\S+)\s+(\d+)\s+(.+?)\s*$").ok());
static ELAPSED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(?:(\d+)-)?(?:(\d+):)?(\d+):(\d+(?:\.\d+)?)$").ok());

/// The busy or idle status of a tab. An exited tab stays exited, and a working signal from its agent makes it busy.
pub fn pane_activity_status(
    exited: bool,
    working: bool,
    session: Option<ObservedStatus>,
) -> ObservedStatus {
    if exited {
        ObservedStatus::Exited
    } else if working {
        ObservedStatus::Busy
    } else {
        session.unwrap_or(ObservedStatus::Idle)
    }
}

/// One row of the process table.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessRecord {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    /// Milliseconds since the epoch when the process started, when the table says.
    pub started_at: Option<f64>,
    pub memory_bytes: f64,
}

/// The shell process a terminal tab runs, with the start time it was seen with so a reused PID is not taken for it.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessRoot {
    pub tab_id: String,
    pub pid: u32,
    pub started_at: f64,
}

/// A process under a terminal tab.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessActivity {
    pub tab_id: String,
    pub pid: u32,
    pub name: String,
    pub parent_pid: Option<u32>,
    pub started_at: Option<f64>,
    pub memory_bytes: f64,
}

fn elapsed_ms(value: &str) -> Option<f64> {
    let caps = ELAPSED.as_ref()?.captures(value)?;
    let part = |index: usize| {
        caps.get(index)
            .map_or(Some(0.0), |found| found.as_str().parse::<f64>().ok())
    };
    let days = part(1)?;
    let hours = part(2)?;
    let minutes = caps[3].parse::<f64>().ok()?;
    let seconds = caps[4].parse::<f64>().ok()?;
    if minutes > 59.0 || seconds >= 60.0 {
        return None;
    }
    Some((((days * 24.0 + hours) * 60.0 + minutes) * 60.0 + seconds) * 1000.0)
}

/// Parses `ps -axo pid=,ppid=,etime=,rss=,comm=` output. Rows whose elapsed time is not a time are skipped.
pub fn parse_posix_processes(output: &str, now: f64) -> Vec<ProcessRecord> {
    let Some(row) = PS_ROW.as_ref() else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for line in output.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(caps) = row.captures(line) else {
            continue;
        };
        let Some(elapsed) = elapsed_ms(&caps[3]) else {
            continue;
        };
        let (Ok(pid), Ok(parent), Ok(rss)) = (
            caps[1].parse::<u32>(),
            caps[2].parse::<u32>(),
            caps[4].parse::<f64>(),
        ) else {
            continue;
        };
        records.push(ProcessRecord {
            pid,
            parent_pid: Some(parent),
            name: caps[5].chars().take(NAME_MAX).collect(),
            started_at: Some(now - elapsed),
            memory_bytes: rss * 1024.0,
        });
        if records.len() >= MAX_RECORDS {
            break;
        }
    }
    records
}

/// The processes under each root: the root itself and its descendants that started after their parent.
/// A root whose PID is gone, or whose start time differs from the recorded one, is skipped as a reused PID.
pub fn select_process_activity(
    roots: &[ProcessRoot],
    records: &[ProcessRecord],
) -> Vec<ProcessActivity> {
    let limited = &records[..records.len().min(MAX_RECORDS)];
    let by_pid: HashMap<u32, &ProcessRecord> =
        limited.iter().map(|record| (record.pid, record)).collect();
    let mut children: HashMap<u32, Vec<&ProcessRecord>> = HashMap::new();
    for record in limited {
        if let Some(parent) = record.parent_pid {
            children.entry(parent).or_default().push(record);
        }
    }
    let mut found = Vec::new();
    for root in roots {
        let Some(process) = by_pid.get(&root.pid).copied() else {
            continue;
        };
        let Some(started) = process.started_at else {
            continue;
        };
        if (started - root.started_at).abs() > ROOT_START_TOLERANCE_MS {
            continue;
        }
        collect_tree(root, process, &children, &mut found);
    }
    found
}

fn collect_tree(
    root: &ProcessRoot,
    process: &ProcessRecord,
    children: &HashMap<u32, Vec<&ProcessRecord>>,
    found: &mut Vec<ProcessActivity>,
) {
    let mut pending: VecDeque<&ProcessRecord> = VecDeque::from([process]);
    let mut seen: HashSet<u32> = HashSet::new();
    while seen.len() < MAX_PER_ROOT {
        let Some(current) = pending.pop_front() else {
            break;
        };
        if !seen.insert(current.pid) {
            continue;
        }
        found.push(ProcessActivity {
            tab_id: root.tab_id.clone(),
            pid: current.pid,
            name: current.name.clone(),
            parent_pid: current.parent_pid,
            started_at: current.started_at,
            memory_bytes: current.memory_bytes,
        });
        for child in children.get(&current.pid).into_iter().flatten() {
            if let (Some(child_at), Some(parent_at)) = (child.started_at, current.started_at) {
                if child_at >= parent_at {
                    pending.push_back(child);
                }
            }
        }
    }
}

/// Reads the process table with `reader` and selects the activity under the roots. A failed read means no activity,
/// since the badge is optional and must never block the terminal.
pub fn collect_process_activity<F>(roots: &[ProcessRoot], reader: F) -> Vec<ProcessActivity>
where
    F: FnOnce() -> Result<Vec<ProcessRecord>, String>,
{
    if roots.is_empty() {
        return Vec::new();
    }
    match reader() {
        Ok(records) => select_process_activity(roots, &records),
        Err(_) => Vec::new(),
    }
}

/// One timeline entry that matters for file activity.
#[derive(Clone, Debug, PartialEq)]
pub enum TimelineEvent {
    Prompt {
        at: f64,
        text: String,
    },
    Edit {
        at: f64,
        path: String,
        added: u32,
        removed: u32,
    },
    Other,
}

/// One edit a session made to a file, with the prompt that was current at the time.
#[derive(Clone, Debug, PartialEq)]
pub struct EditRecord {
    pub at: f64,
    pub added: u32,
    pub removed: u32,
    pub task: String,
}

/// One session's edits, for working out which session wrote which line.
#[derive(Clone, Debug, PartialEq)]
pub struct BlameSource {
    pub key: String,
    pub label: String,
    /// The agent kind (claude or codex) when known, for its mark in the gutter.
    pub agent: Option<String>,
    pub edits: Vec<EditRecord>,
}

/// The session and prompt that most likely wrote a line.
#[derive(Clone, Debug, PartialEq)]
pub struct LineBlame {
    pub key: String,
    pub label: String,
    pub agent: Option<String>,
    pub task: String,
    pub at: f64,
}

fn shorten(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > TASK_CHARS {
        format!("{}…", flat.chars().take(TASK_CHARS - 1).collect::<String>())
    } else {
        flat
    }
}

fn normalized(path: &str) -> String {
    path.replace('\\', "/")
}

/// A path relative to the folder, with forward slashes. Paths outside the folder come back whole.
fn relative_path(path: &str, folder: &str) -> String {
    let clean = normalized(path);
    let root = normalized(folder);
    let root = root.trim_end_matches('/');
    if !root.is_empty()
        && clean
            .to_lowercase()
            .starts_with(&format!("{}/", root.to_lowercase()))
    {
        return clean.chars().skip(root.chars().count() + 1).collect();
    }
    clean.strip_prefix("./").unwrap_or(&clean).to_owned()
}

fn to_repo_path(prefix: &str, project_path: &str) -> String {
    if prefix.is_empty() {
        project_path.to_owned()
    } else {
        format!("{prefix}/{project_path}")
    }
}

/// The edits a session's timeline records, by repo-relative path, each with the prompt that was current at the time.
pub fn collect_edits(
    events: &[TimelineEvent],
    base: &str,
    prefix: &str,
) -> BTreeMap<String, Vec<EditRecord>> {
    let mut out: BTreeMap<String, Vec<EditRecord>> = BTreeMap::new();
    let mut task = String::new();
    for event in events {
        match event {
            TimelineEvent::Prompt { text, .. } => task = shorten(text),
            TimelineEvent::Edit {
                at,
                path,
                added,
                removed,
            } if !path.is_empty() => {
                let repo = to_repo_path(prefix, &relative_path(path, base));
                out.entry(repo).or_default().push(EditRecord {
                    at: *at,
                    added: *added,
                    removed: *removed,
                    task: task.clone(),
                });
            }
            TimelineEvent::Edit { .. } | TimelineEvent::Other => {}
        }
    }
    out
}

fn blame_of(source: &BlameSource, task: &str, at: f64) -> LineBlame {
    LineBlame {
        key: source.key.clone(),
        label: source.label.clone(),
        agent: source.agent.clone(),
        task: task.to_owned(),
        at,
    }
}

/// Estimates which session wrote each added line. A timeline records how many lines each edit added, not where,
/// so lines are handed out in file order to the edits in time order. One session alone owns every added line.
/// Lines nothing accounts for get no mark.
pub fn blame_lines(added_lines: &[u32], sources: &[BlameSource]) -> BTreeMap<u32, LineBlame> {
    let mut lines = added_lines.to_vec();
    lines.sort_unstable();
    let active: Vec<&BlameSource> = sources
        .iter()
        .filter(|source| !source.edits.is_empty())
        .collect();
    let mut out = BTreeMap::new();
    if lines.is_empty() || active.is_empty() {
        return out;
    }
    if let [only] = active.as_slice() {
        let latest = only
            .edits
            .iter()
            .reduce(|latest, edit| if edit.at >= latest.at { edit } else { latest });
        if let Some(last) = latest {
            for line in lines {
                out.insert(line, blame_of(only, &last.task, last.at));
            }
        }
        return out;
    }
    let mut ordered: Vec<(&BlameSource, &EditRecord)> = active
        .iter()
        .flat_map(|source| source.edits.iter().map(move |edit| (*source, edit)))
        .filter(|(_, edit)| edit.added > 0)
        .collect();
    ordered.sort_by(|a, b| a.1.at.total_cmp(&b.1.at));
    let mut next = 0;
    for (source, edit) in ordered {
        for _ in 0..edit.added {
            let Some(&line) = lines.get(next) else {
                return out;
            };
            out.insert(line, blame_of(source, &edit.task, edit.at));
            next += 1;
        }
    }
    out
}

/// How long ago, in the plain words a list needs.
pub fn ago(at: f64, now: f64) -> String {
    let minutes = ((now - at) / 60_000.0).round().max(0.0);
    if minutes < 1.0 {
        return "just now".to_owned();
    }
    if minutes < 60.0 {
        return format!("{minutes}m ago");
    }
    let hours = (minutes / 60.0).round();
    if hours < 48.0 {
        return format!("{hours}h ago");
    }
    format!("{}d ago", (hours / 24.0).round())
}
