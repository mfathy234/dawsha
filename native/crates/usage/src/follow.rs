//! The one reader of session files for usage in the process. Every caller shares it, so a file
//! that grew is read only from where the last read stopped, whoever asked, and a file is never
//! passed over twice at once. No line of a file is kept: only the parser's totals and an offset.
use crate::parse::{UsageFile, UsageParser};
use crate::scan::Candidate;
use crate::tail::{Lines, Tail, TailRead};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

/// Files remembered; the one asked for longest ago goes first.
const FILES_MAX: usize = 50_000;
/// A file left alone this long gives up its parser and keeps its totals; if it grows after all,
/// it is read once more from its start.
const SETTLED: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Default)]
struct Followed {
    tail: Tail,
    parser: Option<UsageParser>,
    file: Option<UsageFile>,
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
pub fn read_usage(candidate: &Candidate) -> Option<(UsageFile, TailRead)> {
    let followed = followed(&candidate.path);
    // Held for the whole read: a second caller waits and then finds the file unchanged.
    let mut followed = lock(&followed);
    let Followed { tail, parser, file } = &mut *followed;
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
    let settled = std::fs::metadata(&candidate.path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age >= SETTLED);
    if settled {
        *parser = None;
    }
    let mut file = file.clone()?;
    file.session_id = file.session_id.or_else(|| candidate.session_id.clone());
    file.cwd = file.cwd.or_else(|| candidate.cwd.clone());
    Some((file, read))
}

/// The usage a candidate file holds, read from where the last read of it stopped.
pub fn usage_file(candidate: &Candidate) -> Option<UsageFile> {
    read_usage(candidate).map(|(file, _)| file)
}
