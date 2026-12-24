//! Active spans of a session, read from the timestamps of its transcript. A transcript that grew is read only from where the last read stopped.

use chrono::DateTime;
use dawsha_agents::scan::Agent;
use dawsha_usage::state::{Keep, Reader, Writer};
use dawsha_usage::tail::{Lines, Tail};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

/// A span of activity: first and last activity in milliseconds.
pub type Span = (i64, i64);

/// Activity less than this far apart is one span.
pub const ACTIVE_GAP_MS: i64 = 5 * 60_000;
/// Every span counts at least this long, so a single message still shows some work.
const MIN_SPAN_MS: i64 = 60_000;
const DEFAULT_LIMIT: usize = 50_000;
/// The name of this reader's state files.
const KIND: &str = "spans";

#[derive(Default)]
struct Cache {
    entries: HashMap<PathBuf, Arc<Mutex<Entry>>>,
    order: VecDeque<PathBuf>,
}

/// What is kept of one transcript: where it was read up to and its spans, never its lines.
struct Entry {
    agent: Agent,
    tail: Tail,
    /// The merged activity, before the least length of a span is applied.
    raw: Vec<Span>,
    spans: Arc<Vec<Span>>,
    /// Whether something was read since the state was last written.
    changed: bool,
    saved: Option<Instant>,
}

impl Lines for Entry {
    fn restart(&mut self) {
        self.raw.clear();
    }

    fn line(&mut self, line: &str) {
        // Every record carries its time; a line without the word has none to give.
        if !line.contains("timestamp") {
            return;
        }
        let mut times = Vec::new();
        if let Ok(value) = serde_json::from_str::<Value>(line.trim()) {
            collect_times(&value, self.agent, &mut times);
        }
        for at in times {
            add_time(&mut self.raw, at);
        }
    }
}

/// Reads and caches the active spans of transcripts; the oldest entry goes first when the cache is full.
/// A transcript that grew is read only from where the last read stopped, and one transcript is
/// never read twice at once.
pub struct WorkSpanReader {
    limit: usize,
    cache: Mutex<Cache>,
    bytes: AtomicU64,
    /// Where long transcripts keep how far they were read, for the next run of the app.
    keep: Option<Keep>,
}

impl Default for WorkSpanReader {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkSpanReader {
    /// A reader that keeps up to 50,000 transcripts.
    pub fn new() -> Self {
        Self::with_limit(DEFAULT_LIMIT)
    }

    /// A reader that keeps up to `limit` transcripts.
    pub fn with_limit(limit: usize) -> Self {
        Self {
            limit,
            cache: Mutex::new(Cache::default()),
            bytes: AtomicU64::new(0),
            keep: None,
        }
    }

    /// The same reader, keeping the offset and spans of long transcripts as `keep` says, so a
    /// restart of the app goes on from there.
    pub fn with_keep(mut self, keep: Keep) -> Self {
        self.keep = Some(keep);
        self
    }

    /// The bytes of transcripts this reader has read so far.
    pub fn bytes_read(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    /// The spans of the transcript at `path`; an unchanged file returns the cached spans.
    pub fn read(&self, path: &Path, agent: Agent) -> Result<Arc<Vec<Span>>, String> {
        let entry = lock(&self.cache).entry(self.limit, path, agent, self.keep.as_ref());
        // Held for the whole read: a second caller waits and then finds the file unchanged.
        let mut entry = lock(&entry);
        if entry.agent != agent {
            *entry = Entry::new(agent);
        }
        let mut tail = std::mem::take(&mut entry.tail);
        let read = tail.read(path, &mut *entry);
        entry.tail = tail;
        let read = match read {
            Ok(read) => read,
            Err(_) => {
                *entry = Entry::new(agent);
                return Err(UNREADABLE.to_string());
            }
        };
        self.bytes.fetch_add(read.bytes, Ordering::Relaxed);
        if read.bytes > 0 || read.restarted {
            entry.spans = Arc::new(finished(&entry.raw));
            entry.changed = true;
        }
        if let Some(keep) = &self.keep {
            entry.keep(path, keep);
        }
        Ok(entry.spans.clone())
    }
}

impl Entry {
    fn new(agent: Agent) -> Self {
        Self {
            agent,
            tail: Tail::default(),
            raw: Vec::new(),
            spans: Arc::default(),
            changed: false,
            saved: None,
        }
    }

    /// The entry the last run kept for this transcript, when its state is whole and of this agent.
    fn resumed(path: &Path, agent: Agent, keep: &Keep) -> Option<Self> {
        let state = keep.load(KIND, path)?;
        let mut from = Reader::new(&state);
        if from.text()? != format!("{agent:?}") {
            return None;
        }
        let tail = Tail::load(&mut from)?;
        let mut raw = Vec::new();
        for _ in 0..from.count(16)? {
            raw.push((from.i64()?, from.i64()?));
        }
        let ordered = raw.iter().all(|(start, end)| start <= end)
            && raw.windows(2).all(|pair| pair[0].1 < pair[1].0);
        (from.done() && ordered).then(|| Self {
            spans: Arc::new(finished(&raw)),
            tail,
            raw,
            ..Self::new(agent)
        })
    }

    /// Keeps the offset and the spans together, so a start after a crash counts nothing twice.
    fn keep(&mut self, path: &Path, keep: &Keep) {
        if !self.changed || !keep.due(self.tail.size(), self.saved) {
            return;
        }
        let mut to = Writer::default();
        to.text(&format!("{:?}", self.agent));
        self.tail.save(&mut to);
        to.u64(self.raw.len() as u64);
        for (start, end) in &self.raw {
            to.i64(*start);
            to.i64(*end);
        }
        keep.store(KIND, path, &to.bytes);
        self.changed = false;
        self.saved = Some(Instant::now());
    }
}

impl Cache {
    fn entry(
        &mut self,
        limit: usize,
        path: &Path,
        agent: Agent,
        keep: Option<&Keep>,
    ) -> Arc<Mutex<Entry>> {
        if let Some(entry) = self.entries.get(path) {
            return entry.clone();
        }
        while self.entries.len() >= limit {
            match self.order.pop_front() {
                Some(oldest) => {
                    self.entries.remove(&oldest);
                }
                None => break,
            }
        }
        let resumed = keep.and_then(|keep| Entry::resumed(path, agent, keep));
        let entry = Arc::new(Mutex::new(resumed.unwrap_or_else(|| Entry::new(agent))));
        self.order.push_back(path.to_path_buf());
        self.entries.insert(path.to_path_buf(), entry.clone());
        entry
    }
}

const UNREADABLE: &str = "Could not read session activity.";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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

/// Adds one activity time to merged spans kept in order, joining those less than the active gap apart.
fn add_time(raw: &mut Vec<Span>, at: i64) {
    let from = raw.partition_point(|span| span.1 < at - ACTIVE_GAP_MS);
    match raw.get_mut(from) {
        Some(span) if span.0 <= at + ACTIVE_GAP_MS => {
            span.0 = span.0.min(at);
            span.1 = span.1.max(at);
        }
        _ => {
            raw.insert(from, (at, at));
            return;
        }
    }
    while let Some(next) = raw.get(from + 1).copied() {
        if next.0 - raw[from].1 > ACTIVE_GAP_MS {
            break;
        }
        raw[from].1 = raw[from].1.max(next.1);
        raw.remove(from + 1);
    }
}

/// Each span counts at least a minute.
fn finished(raw: &[Span]) -> Vec<Span> {
    raw.iter()
        .map(|(start, end)| (*start, (*end).max(start + MIN_SPAN_MS)))
        .collect()
}

/// Sorts the activity times and merges those less than the active gap apart; each span counts at least a minute.
pub fn merge_spans(times: Vec<i64>) -> Vec<Span> {
    let mut raw = Vec::new();
    for at in times {
        add_time(&mut raw, at);
    }
    finished(&raw)
}
