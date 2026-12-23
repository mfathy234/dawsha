//! Ports tests/unit/sessionLogTail.test.ts: reading session logs incrementally, chunked feeding, size limits, and misses.

use dawsha_timeline::log_tail::{
    LogAgent, LogParser, LogRequest, LogResult, LogTail, LOG_MAX_BYTES,
};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct LineList(Vec<String>);

impl LogParser<Vec<String>> for LineList {
    fn feed(&mut self, text: &str) {
        self.0.extend(
            text.split('\n')
                .filter(|line| !line.is_empty())
                .map(String::from),
        );
    }

    fn snapshot(&self) -> Vec<String> {
        self.0.clone()
    }
}

fn line_list(_: LogAgent) -> Box<dyn LogParser<Vec<String>>> {
    Box::new(LineList(Vec::new()))
}

struct Fixture {
    dir: PathBuf,
    path: PathBuf,
    located: Arc<AtomicUsize>,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dawsha-tail-{}-{tag}", std::process::id()));
        fs::create_dir_all(&dir).ok();
        let path = dir.join("s1.jsonl");
        Self {
            dir,
            path,
            located: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn tail(&self) -> LogTail<Vec<String>> {
        let path = self.path.clone();
        let located = Arc::clone(&self.located);
        LogTail::new(line_list, move |_| {
            located.fetch_add(1, Ordering::SeqCst);
            Some(path.clone())
        })
    }

    fn write(&self, text: &str) {
        fs::write(&self.path, text).ok();
    }

    fn append(&self, text: &str) {
        if let Ok(mut file) = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.path)
        {
            file.write_all(text.as_bytes()).ok();
        }
    }

    fn located(&self) -> usize {
        self.located.load(Ordering::SeqCst)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).ok();
    }
}

fn request(version: Option<&str>) -> LogRequest {
    LogRequest {
        agent: LogAgent::Claude,
        session_id: Some("s1".into()),
        folder: String::new(),
        version: version.map(String::from),
    }
}

fn loaded(result: LogResult<Vec<String>>) -> (Vec<String>, String, bool) {
    match result {
        LogResult::Loaded {
            value,
            version,
            truncated,
            ..
        } => (value, version, truncated),
        other => panic!("expected a loaded log, got {other:?}"),
    }
}

#[test]
fn reads_whole_lines_then_only_what_was_added_and_answers_unchanged_for_the_held_version() {
    let f = Fixture::new("whole");
    let mut tail = f.tail();
    f.write("a\nb\npartial");
    let (value, version, truncated) = loaded(tail.read(&request(None), None));
    assert_eq!(value, vec!["a", "b"]);
    assert!(!truncated);
    assert_eq!(
        tail.read(&request(Some(&version)), None),
        LogResult::Unchanged
    );
    f.append(" line\nc\n");
    let (value, _, _) = loaded(tail.read(&request(Some(&version)), None));
    assert_eq!(value, vec!["a", "b", "partial line", "c"]);
    assert_eq!(f.located(), 1);
}

#[test]
fn reads_a_log_again_from_the_start_when_it_shrank() {
    let f = Fixture::new("shrink");
    let mut tail = f.tail();
    f.write("a\nb\nc\n");
    tail.read(&request(None), None);
    f.write("x\n");
    assert_eq!(loaded(tail.read(&request(None), None)).0, vec!["x"]);
}

#[test]
fn reads_only_the_end_of_a_log_past_the_size_limit_from_a_whole_line() {
    let f = Fixture::new("big");
    let mut tail = f.tail();
    let line = format!("{}\n", "x".repeat(1023));
    f.write(&line.repeat((LOG_MAX_BYTES / 1024 + 4) as usize));
    let (value, _, truncated) = loaded(tail.read(&request(None), None));
    assert!(truncated);
    assert!(value.iter().all(|entry| entry.len() == 1023));
}
