//! Ports tests/unit/sessionLogTail.test.ts: reading session logs incrementally, chunked feeding, size limits, and misses.

use dawsha_timeline::log_tail::{
    read_lines, start_offset, LogAgent, LogParser, LogRequest, LogResult, LogTail, LOG_MAX_BYTES,
};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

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

    fn tail_that_finds_when_present(&self) -> LogTail<Vec<String>> {
        let path = self.path.clone();
        let located = Arc::clone(&self.located);
        LogTail::new(line_list, move |_| {
            located.fetch_add(1, Ordering::SeqCst);
            path.exists().then(|| path.clone())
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
fn feeds_a_log_in_chunks_without_losing_a_line_even_one_longer_than_a_chunk() {
    let f = Fixture::new("chunks");
    let mut tail = f.tail().with_chunk_bytes(16);
    let long = "y".repeat(100);
    f.write(&format!("a\nbb\n{long}\nccc\ndd\npartial"));
    assert_eq!(
        loaded(tail.read(&request(None), None)).0,
        vec![
            "a".to_string(),
            "bb".into(),
            long.clone(),
            "ccc".into(),
            "dd".into()
        ]
    );
    f.append(" line\n");
    assert_eq!(
        loaded(tail.read(&request(None), None))
            .0
            .last()
            .map(String::as_str),
        Some("partial line")
    );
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

#[test]
fn answers_no_session_for_a_missing_log() {
    let f = Fixture::new("missing");
    assert_eq!(f.tail().read(&request(None), None), LogResult::NoSession);
}

#[test]
fn repeated_reads_of_one_session_return_the_same_lines() {
    let f = Fixture::new("repeat");
    let mut tail = f.tail();
    f.write("a\n");
    let results: Vec<_> = (0..3)
        .map(|_| loaded(tail.read(&request(None), None)).0)
        .collect();
    assert!(results.iter().all(|value| value == &vec!["a".to_string()]));
}

#[test]
fn a_missing_log_is_looked_for_again_once_the_miss_time_has_passed_so_a_new_session_fills_in() {
    let f = Fixture::new("ttl0");
    let mut tail = f
        .tail_that_finds_when_present()
        .with_miss_ttl(Duration::ZERO);
    assert_eq!(tail.read(&request(None), None), LogResult::NoSession);
    f.write("first\n");
    assert_eq!(loaded(tail.read(&request(None), None)).0, vec!["first"]);
}

#[test]
fn a_missing_log_stays_missing_within_the_miss_time_so_it_is_not_searched_for_on_every_poll() {
    let f = Fixture::new("stays");
    let mut tail = f.tail_that_finds_when_present();
    tail.read(&request(None), None);
    f.write("first\n");
    assert_eq!(tail.read(&request(None), None), LogResult::NoSession);
    assert_eq!(f.located(), 1);
}

#[test]
fn lets_a_background_reader_remember_a_miss_longer_while_a_foreground_reader_still_looks_again() {
    let f = Fixture::new("background");
    let mut tail = f
        .tail_that_finds_when_present()
        .with_miss_ttl(Duration::ZERO);
    let long = Some(Duration::from_secs(60));
    tail.read(&request(None), long);
    tail.read(&request(None), long);
    assert_eq!(f.located(), 1);
    f.write("first\n");
    assert_eq!(tail.read(&request(None), long), LogResult::NoSession);
    assert_eq!(loaded(tail.read(&request(None), None)).0, vec!["first"]);
    assert_eq!(f.located(), 2);
}

#[test]
fn reads_complete_lines_only_and_starts_at_the_beginning_of_small_logs() {
    let f = Fixture::new("lines");
    f.write("one\ntwo\nthree");
    let read = read_lines(&f.path, 0, 13).ok();
    assert_eq!(
        read.map(|r| (r.text, r.used)),
        Some(("one\ntwo\n".to_string(), 8))
    );
    assert_eq!(start_offset(&f.path, 13).ok(), Some((0, false)));
}
