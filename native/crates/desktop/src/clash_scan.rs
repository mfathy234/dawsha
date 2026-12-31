//! Reads the open sessions' logs, and the files two of them changed. Runs on a thread of its own.

use crate::clash::{Ask, Found, Side};
use dawsha_core::local_path::{is_local, stays_local};
use dawsha_git::{run_git, QUICK_TIMEOUT};
use dawsha_sessions::timeline::log_locator;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::clash::{
    by_file, clashes, diff_lines, file_key, holds, Hold, Uncommitted, Writer,
};
use dawsha_timeline::clash_edits::{from_agy, from_events, SessionEdits};
use dawsha_timeline::clash_rows::{rows, Row};
use dawsha_timeline::log_tail::{read_lines, start_offset, LogAgent, LogResult, LogTail};
use dawsha_timeline::session_timeline::timeline_tail;
use dawsha_timeline::timeline::{relative_path, TimelineEvent};
use dawsha_timeline::LocatableEdit;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Older edits are not watched.
const RECENT_MS: i64 = 24 * 60 * 60 * 1000;
/// The newest edits held for one session.
const EDITS_MAX: usize = 300;
/// The most shared files looked at in one pass.
const FILES_MAX: usize = 20;
/// A bigger file is not read, so its lines are not known.
const FILE_MAX: u64 = 1024 * 1024;
/// How long git's answer about an unchanged file is trusted.
const GIT_TRUSTED: Duration = Duration::from_secs(15);

/// One session's log as far as it was read.
struct Followed {
    session_id: Option<String>,
    tail: LogTail<Vec<TimelineEvent>>,
    version: Option<String>,
    /// An Antigravity log's size when it was read.
    size: u64,
    edits: SessionEdits,
}

struct Answer {
    at: Instant,
    modified: Option<SystemTime>,
    size: u64,
    dirty: Uncommitted,
}

/// A file that sessions edited.
struct Target {
    full: PathBuf,
    shown: String,
}

/// A session, the file it edited and the edit.
type Edited = (u64, String, LocatableEdit);

pub struct Scanner {
    homes: SessionHomes,
    sessions: HashMap<u64, Followed>,
    answers: HashMap<String, Answer>,
}

impl Scanner {
    pub fn new(homes: SessionHomes) -> Self {
        Self {
            homes,
            sessions: HashMap::new(),
            answers: HashMap::new(),
        }
    }

    /// Every pair of sessions that changed one file.
    pub fn scan(&mut self, asks: &[Ask], now_ms: i64) -> Vec<Found> {
        self.sessions
            .retain(|session, _| asks.iter().any(|ask| ask.session == *session));
        for ask in asks {
            self.follow(ask);
        }
        let (edits, targets) = self.collect(asks, now_ms - RECENT_MS);
        let files = by_file(edits);
        self.answers.retain(|key, _| files.contains_key(key));
        let mut found = Vec::new();
        for (key, mut writers) in files.into_iter().take(FILES_MAX) {
            let Some(target) = targets.get(&key) else {
                continue;
            };
            for writer in &mut writers {
                writer.committed_at = self
                    .sessions
                    .get(&writer.session)
                    .and_then(|followed| followed.edits.committed_at);
            }
            found.extend(self.judge(key, target, &writers));
        }
        found.sort_by_key(|found| found.shared.is_empty());
        found
    }

    fn follow(&mut self, ask: &Ask) {
        let homes = &self.homes;
        let followed = self
            .sessions
            .entry(ask.session)
            .or_insert_with(|| Followed {
                session_id: ask.request.session_id.clone(),
                tail: timeline_tail(log_locator(homes.clone())),
                version: None,
                size: 0,
                edits: SessionEdits::default(),
            });
        if followed.session_id != ask.request.session_id {
            followed.session_id = ask.request.session_id.clone();
            followed.version = None;
            followed.size = 0;
            followed.edits = SessionEdits::default();
        }
        if ask.request.agent == LogAgent::Agy {
            let Some(path) = log_locator(homes.clone())(&ask.request) else {
                return;
            };
            if let Some((size, edits)) = read_agy(&path, followed.size) {
                followed.size = size;
                followed.edits = edits;
            }
            return;
        }
        let mut request = ask.request.clone();
        request.version = followed.version.clone();
        match followed.tail.read(&request, None) {
            LogResult::Loaded { value, version, .. } => {
                followed.edits = from_events(&value);
                followed.version = Some(version);
            }
            LogResult::Unchanged => {}
            LogResult::NoSession => {
                followed.edits = SessionEdits::default();
                followed.version = None;
            }
        }
    }

    /// The recent edits by file, and where each file is.
    fn collect(&self, asks: &[Ask], since: i64) -> (Vec<Edited>, HashMap<String, Target>) {
        let mut resolved: HashMap<(String, String), Option<PathBuf>> = HashMap::new();
        let mut targets: HashMap<String, Target> = HashMap::new();
        let mut out = Vec::new();
        for ask in asks {
            let Some(followed) = self.sessions.get(&ask.session) else {
                continue;
            };
            let folder = &ask.request.folder;
            let recent = followed.edits.edits.iter().rev();
            for (raw, edit) in recent.filter(|(_, edit)| edit.at >= since).take(EDITS_MAX) {
                let full = resolved
                    .entry((folder.clone(), raw.clone()))
                    .or_insert_with(|| resolve(folder, raw));
                let Some(full) = full else {
                    continue;
                };
                let text = full.to_string_lossy().into_owned();
                let key = file_key(&text);
                targets.entry(key.clone()).or_insert_with(|| {
                    let plain = text.strip_prefix(r"\\?\").unwrap_or(&text);
                    Target {
                        full: PathBuf::from(plain),
                        shown: relative_path(plain, folder),
                    }
                });
                out.push((ask.session, key, edit.clone()));
            }
        }
        (out, targets)
    }

    fn dirty(&mut self, key: &str, full: &Path) -> Uncommitted {
        let Ok(info) = std::fs::metadata(full) else {
            return Uncommitted::Nothing;
        };
        let (modified, size) = (info.modified().ok(), info.len());
        if let Some(answer) = self.answers.get(key) {
            let same = answer.modified == modified && answer.size == size;
            if same && answer.at.elapsed() < GIT_TRUSTED {
                return answer.dirty.clone();
            }
        }
        let dirty = uncommitted(full);
        let answer = Answer {
            at: Instant::now(),
            modified,
            size,
            dirty: dirty.clone(),
        };
        self.answers.insert(key.to_string(), answer);
        dirty
    }

    fn judge(&mut self, key: String, target: &Target, writers: &[Writer]) -> Vec<Found> {
        let dirty = self.dirty(&key, &target.full);
        let file = read_small(&target.full);
        let held = holds(file.as_deref(), &dirty, writers);
        clashes(&held)
            .into_iter()
            .filter_map(|clash| {
                let side = |at: usize| {
                    let hold = held.get(at)?;
                    Some(Side {
                        session: hold.session,
                        rows: side_rows(file.as_deref(), hold, writers, &clash.shared),
                    })
                };
                Some(Found {
                    key: key.clone(),
                    shown: target.shown.clone(),
                    sides: [side(clash.first)?, side(clash.second)?],
                    shared: clash.shared.clone(),
                    known: clash.known,
                    stamp: clash.stamp,
                })
            })
            .collect()
    }
}

fn side_rows(
    file: Option<&str>,
    hold: &Hold,
    writers: &[Writer],
    shared: &BTreeSet<usize>,
) -> Vec<Row> {
    let (edit, start) = hold.shown(shared);
    let Some(writer) = writers.iter().find(|w| w.session == hold.session) else {
        return Vec::new();
    };
    // With no known line, the newest edit is the one to show.
    edit.and_then(|at| writer.edits.get(at))
        .or_else(|| writer.edits.last())
        .map(|edit| rows(file, edit, start, &hold.lines, shared))
        .unwrap_or_default()
}

/// The file an agent named, when it is on this PC and there.
fn resolve(folder: &str, raw: &str) -> Option<PathBuf> {
    let path = Path::new(raw);
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(folder).join(path)
    };
    if !is_local(&full) || !stays_local(&full) {
        return None;
    }
    std::fs::canonicalize(&full)
        .ok()
        .filter(|real| is_local(real))
}

fn read_small(path: &Path) -> Option<String> {
    let info = std::fs::metadata(path).ok()?;
    if !info.is_file() || info.len() > FILE_MAX {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// What git has not committed of one file. A folder outside git counts as all of it.
fn uncommitted(full: &Path) -> Uncommitted {
    let name = full.file_name().and_then(|name| name.to_str());
    let (Some(folder), Some(name)) = (full.parent(), name) else {
        return Uncommitted::All;
    };
    let git = |args: &[&str]| {
        run_git(folder, args, QUICK_TIMEOUT)
            .ok()
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let status = git(&[
        "--no-optional-locks",
        "status",
        "--porcelain",
        "--ignored",
        "--",
        name,
    ]);
    match status {
        None => Uncommitted::All,
        Some(text) if text.trim().is_empty() => Uncommitted::Nothing,
        Some(text) if text.starts_with("??") || text.starts_with("!!") => Uncommitted::All,
        Some(_) => {
            let diff = git(&[
                "--no-optional-locks",
                "diff",
                "HEAD",
                "--unified=0",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--",
                name,
            ]);
            let lines = diff.map(|text| diff_lines(&text)).unwrap_or_default();
            if lines.is_empty() {
                Uncommitted::All
            } else {
                Uncommitted::Lines(lines)
            }
        }
    }
}

/// An Antigravity log's size and edits, when it has grown or shrunk since `known`.
fn read_agy(path: &Path, known: u64) -> Option<(u64, SessionEdits)> {
    let size = std::fs::metadata(path).ok()?.len();
    if size == known {
        return None;
    }
    let (offset, _) = start_offset(path, size).ok()?;
    let read = read_lines(path, offset, size).ok()?;
    Some((size, from_agy(&read.text)))
}
