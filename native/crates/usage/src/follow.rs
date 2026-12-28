//! The one reader of session files for usage in the process. Every caller shares it, so a file
//! that grew is read only from where the last read stopped, whoever asked, and a file is never
//! passed over twice at once. No line of a file is kept: only the parser's totals and an offset.
use crate::parse::{UsageFile, UsageParser};
use crate::scan::Candidate;
use crate::state::{Keep, Reader, Writer};
use crate::tail::{Lines, Tail, TailRead};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// Files remembered; the one asked for longest ago goes first.
const FILES_MAX: usize = 50_000;
/// A file left alone this long gives up its parser and keeps its totals; if it grows after all,
/// it is read once more from its start.
const SETTLED: Duration = Duration::from_secs(6 * 60 * 60);

/// The name of this follower's state files.
const KIND: &str = "usage";

#[derive(Default)]
struct Followed {
    tail: Tail,
    parser: Option<UsageParser>,
    file: Option<UsageFile>,
    /// Whether the state kept from the last run was looked for.
    resumed: bool,
    /// Whether something was read since the state was last written.
    changed: bool,
    saved: Option<Instant>,
}

impl Followed {
    /// Goes on from the state the last run kept, when there is one for this agent's file.
    fn resume(&mut self, candidate: &Candidate, keep: &Keep) {
        let Some(state) = keep.load(KIND, &candidate.path) else {
            return;
        };
        let mut from = Reader::new(&state);
        let kept = from.u32() == Some(agent_code(candidate.agent));
        let tail = Tail::load(&mut from).filter(|_| kept);
        let parser = UsageParser::load(candidate.agent, &mut from);
        if let (Some(tail), Some(parser)) = (tail, parser) {
            self.tail = tail;
            self.parser = Some(parser);
        }
    }

    /// Keeps the offset and the totals together, so a start after a crash counts nothing twice.
    fn keep(&mut self, candidate: &Candidate, keep: &Keep) {
        let Some(parser) = self.parser.as_ref() else {
            return;
        };
        if !self.changed || !keep.due(self.tail.size(), self.saved) {
            return;
        }
        let mut to = Writer::default();
        to.u32(agent_code(candidate.agent));
        self.tail.save(&mut to);
        parser.save(&mut to);
        keep.store(KIND, &candidate.path, &to.bytes);
        self.changed = false;
        self.saved = Some(Instant::now());
    }
}

fn agent_code(agent: crate::agent::Agent) -> u32 {
    match agent {
        crate::agent::Agent::Claude => 1,
        crate::agent::Agent::Codex => 2,
        crate::agent::Agent::Agy => 3,
    }
}

struct Feed<'a> {
    candidate: &'a Candidate,
    parser: &'a mut Option<UsageParser>,
}

impl Lines for Feed<'_> {
    fn restart(&mut self) {
        *self.parser = Some(UsageParser::for_agent(self.candidate.agent));
    }

    fn line(&mut self, line: &str) {
        if let Some(parser) = self.parser.as_mut() {
            parser.push(line);
        }
    }
}

#[derive(Default)]
struct Shared {
    files: HashMap<PathBuf, (u64, Arc<Mutex<Followed>>)>,
    tick: u64,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Mutex::default);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn followed(path: &PathBuf) -> Arc<Mutex<Followed>> {
    let mut shared = lock(&SHARED);
    shared.tick += 1;
    let tick = shared.tick;
    if shared.files.len() >= FILES_MAX && !shared.files.contains_key(path) {
        let oldest = shared
            .files
            .iter()
            .min_by_key(|(_, (used, _))| *used)
            .map(|(path, _)| path.clone());
        if let Some(oldest) = oldest {
            shared.files.remove(&oldest);
        }
    }
    let entry = shared.files.entry(path.clone()).or_default();
    entry.0 = tick;
    Arc::clone(&entry.1)
}

/// The usage a candidate file holds and what reading it took; None when it cannot be read.
/// With `keep`, a long file's offset and totals are kept there for the next run of the app.
pub fn read_usage(candidate: &Candidate, keep: Option<&Keep>) -> Option<(UsageFile, TailRead)> {
    let followed = followed(&candidate.path);
    // Held for the whole read: a second caller waits and then finds the file unchanged.
    let mut followed = lock(&followed);
    if let (false, Some(keep)) = (followed.resumed, keep) {
        followed.resumed = true;
        followed.resume(candidate, keep);
    }
    let Followed {
        tail, parser, file, ..
    } = &mut *followed;
    // Totals without their parser cannot take more lines: a changed file starts again.
    if parser.is_none() && !(file.is_some() && tail.unchanged(&candidate.path)) {
        *tail = Tail::default();
    }
    let read = tail.read(&candidate.path, &mut Feed { candidate, parser });
    let read = match read {
        Ok(read) => read,
        Err(_) => {
            *followed = Followed::default();
            return None;
        }
    };
    if read.bytes > 0 || read.restarted || file.is_none() {
        *file = parser.as_ref().map(UsageParser::usage);
    }
    followed.changed |= read.bytes > 0 || read.restarted;
    if let Some(keep) = keep {
        followed.keep(candidate, keep);
    }
    let settled = std::fs::metadata(&candidate.path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age >= SETTLED);
    if settled {
        followed.parser = None;
    }
    let mut file = followed.file.clone()?;
    file.session_id = file.session_id.or_else(|| candidate.session_id.clone());
    file.cwd = file.cwd.or_else(|| candidate.cwd.clone());
    file.helper |= crate::scan::is_helper_path(&candidate.path);
    Some((file, read))
}

/// The usage a candidate file holds, read from where the last read of it stopped.
pub fn usage_file(candidate: &Candidate, keep: Option<&Keep>) -> Option<UsageFile> {
    read_usage(candidate, keep).map(|(file, _)| file)
}

/// Forgets what this run read of a file, as a restart of the app does.
pub fn forget(path: &Path) {
    lock(&SHARED).files.remove(path);
}
