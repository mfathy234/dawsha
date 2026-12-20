//! Active spans of a session, read from the timestamps of its transcript and cached until the file's size or modified time changes.

use chrono::DateTime;
use dawsha_agents::scan::Agent;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

/// A span of activity: first and last activity in milliseconds.
pub type Span = (i64, i64);

/// Activity less than this far apart is one span.
pub const ACTIVE_GAP_MS: i64 = 5 * 60_000;
/// Every span counts at least this long, so a single message still shows some work.
const MIN_SPAN_MS: i64 = 60_000;
const DEFAULT_LIMIT: usize = 5000;

#[derive(Default)]
struct Cache {
    entries: HashMap<PathBuf, Entry>,
    order: VecDeque<PathBuf>,
}

struct Entry {
    key: String,
    spans: Arc<Vec<Span>>,
}

/// Reads and caches the active spans of transcripts; the oldest entry goes first when the cache is full.
pub struct WorkSpanReader {
    limit: usize,
    cache: Mutex<Cache>,
}

impl Default for WorkSpanReader {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkSpanReader {
    /// A reader that keeps up to 5000 transcripts.
    pub fn new() -> Self {
        Self::with_limit(DEFAULT_LIMIT)
    }

    /// A reader that keeps up to `limit` transcripts.
    pub fn with_limit(limit: usize) -> Self {
        Self {
            limit,
            cache: Mutex::new(Cache::default()),
        }
    }

    /// The spans of the transcript at `path`; an unchanged file returns the cached spans.
    pub fn read(&self, path: &Path, agent: Agent) -> Result<Arc<Vec<Span>>, String> {
        let meta = fs::metadata(path).map_err(|_| UNREADABLE.to_string())?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_millis());
        let key = format!("{agent:?}:{}:{modified}", meta.len());
        if let Some(entry) = lock(&self.cache).entries.get(path) {
            if entry.key == key {
                return Ok(entry.spans.clone());
            }
        }
        let spans = Arc::new(read_spans(path, agent)?);
        let mut cache = lock(&self.cache);
        cache.store(
            self.limit,
            path.to_path_buf(),
            Entry {
                key,
                spans: spans.clone(),
            },
        );
        Ok(spans)
    }
}

impl Cache {
    fn store(&mut self, limit: usize, path: PathBuf, entry: Entry) {
        if self.entries.remove(&path).is_some() {
            self.order.retain(|known| known != &path);
        }
        while self.entries.len() >= limit {
            match self.order.pop_front() {
                Some(oldest) => {
                    self.entries.remove(&oldest);
                }
                None => break,
            }
        }
        self.order.push_back(path.clone());
        self.entries.insert(path, entry);
    }
}

const UNREADABLE: &str = "Could not read session activity.";

fn lock(cache: &Mutex<Cache>) -> MutexGuard<'_, Cache> {
    cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read_spans(path: &Path, agent: Agent) -> Result<Vec<Span>, String> {
    let file = File::open(path).map_err(|_| UNREADABLE.to_string())?;
    let mut reader = BufReader::new(file);
    let mut times = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = reader
            .read_until(b'\n', &mut line)
            .map_err(|_| UNREADABLE.to_string())?;
        if read == 0 {
            break;
        }
        let text = String::from_utf8_lossy(&line);
        if let Ok(value) = serde_json::from_str::<Value>(text.trim()) {
            collect_times(&value, agent, &mut times);
        }
    }
    Ok(merge_spans(times))
}

fn collect_times(value: &Value, agent: Agent, times: &mut Vec<i64>) {
    let Some(row) = value.as_object() else {
        return;
    };
    push_time(row.get("timestamp"), times);
    if agent == Agent::Codex && row.get("type").and_then(Value::as_str) == Some("session_meta") {
        push_time(
            row.get("payload")
                .and_then(|payload| payload.get("timestamp")),
            times,
        );
    }
}

fn push_time(value: Option<&Value>, times: &mut Vec<i64>) {
    let Some(text) = value.and_then(Value::as_str) else {
        return;
    };
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        times.push(at.timestamp_millis());
    }
}

/// Sorts the activity times and merges those less than the active gap apart; each span counts at least a minute.
pub fn merge_spans(mut times: Vec<i64>) -> Vec<Span> {
    times.sort_unstable();
    let mut spans: Vec<Span> = Vec::new();
    for at in times {
        match spans.last_mut() {
            Some(last) if at - last.1 <= ACTIVE_GAP_MS => last.1 = at,
            _ => spans.push((at, at)),
        }
    }
    spans
        .into_iter()
        .map(|(start, end)| (start, end.max(start + MIN_SPAN_MS)))
        .collect()
}
