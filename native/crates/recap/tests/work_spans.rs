//! Ported from tests/unit/workSpans.test.ts: active spans read from a transcript's timestamps, with a cache keyed by size and modified time.

use chrono::{DateTime, SecondsFormat, Utc};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_spans::WorkSpanReader;
use std::fs::{self, FileTimes};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

fn base() -> i64 {
    DateTime::parse_from_rfc3339("2026-10-16T10:00:00Z")
        .expect("a valid time")
        .timestamp_millis()
}

fn at(minutes: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(base() + minutes * 60_000)
        .expect("a valid time")
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-work-spans-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

fn file(dir: &Path, name: &str, lines: &[String]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, lines.join("\n")).expect("a transcript file");
    path
}

fn record(timestamp: &str) -> String {
    format!(r#"{{"timestamp":"{timestamp}"}}"#)
}

#[test]
fn reads_every_record_including_the_middle_of_a_long_transcript_and_out_of_order_times() {
    for agent in [Agent::Claude, Agent::Codex] {
        let dir = scratch(&format!("long-{agent:?}"));
        let padding = "x".repeat(100_000);
        let mut lines: Vec<String> = [0, 4, 8, 12, 16, 20, 60, 64, 62]
            .iter()
            .map(|m| format!(r#"{{"timestamp":"{}","content":"{padding}"}}"#, at(*m)))
            .collect();
        lines.push("{incomplete".to_string());
        let path = file(&dir, "session.jsonl", &lines);
        let spans = WorkSpanReader::new().read(&path, agent).expect("spans");
        assert_eq!(
            spans.as_slice(),
            [
                (base(), base() + 20 * 60_000),
                (base() + 60 * 60_000, base() + 64 * 60_000)
            ]
        );
    }
}

#[test]
fn reads_codex_metadata_timestamps_and_ignores_malformed_records_and_invalid_timestamps() {
    let dir = scratch("codex-meta");
    let lines = vec![
        format!(
            r#"{{"type":"session_meta","payload":{{"timestamp":"{}"}}}}"#,
            at(0)
        ),
        r#"{"timestamp":"bad"}"#.to_string(),
        record(&at(4)),
        r#"{"timestamp":123}"#.to_string(),
    ];
    let path = file(&dir, "session.jsonl", &lines);
    let spans = WorkSpanReader::new()
        .read(&path, Agent::Codex)
        .expect("spans");
    assert_eq!(spans.as_slice(), [(base(), base() + 4 * 60_000)]);
}

#[test]
fn reuses_unchanged_spans_and_invalidates_on_size_or_modified_time_changes() {
    let dir = scratch("cache");
    let path = file(&dir, "session.jsonl", &[record(&at(0)), record(&at(4))]);
    let reader = WorkSpanReader::new();
    let first = reader.read(&path, Agent::Claude).expect("spans");
    let again = reader.read(&path, Agent::Claude).expect("spans");
    assert!(Arc::ptr_eq(&first, &again));

    let mut appended = fs::read_to_string(&path).expect("the transcript");
    appended.push_str(&format!("\n{}", record(&at(8))));
    fs::write(&path, appended).expect("append");
    let grown = reader.read(&path, Agent::Claude).expect("spans");
    assert_eq!(grown.as_slice(), [(base(), base() + 8 * 60_000)]);

    fs::write(
        &path,
        [record(&at(0)), record(&at(4)), record(&at(9))].join("\n"),
    )
    .expect("rewrite");
    let later = SystemTime::now() + Duration::from_secs(2);
    fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|handle| handle.set_times(FileTimes::new().set_modified(later)))
        .expect("modified time");
    let rewritten = reader.read(&path, Agent::Claude).expect("spans");
    assert_eq!(rewritten.as_slice(), [(base(), base() + 9 * 60_000)]);
}

#[test]
fn evicts_old_files_at_the_cache_limit_and_retries_after_read_failures() {
    let dir = scratch("evict");
    let a = file(&dir, "a.jsonl", &[record(&at(0))]);
    let b = file(&dir, "b.jsonl", &[record(&at(1))]);
    let reader = WorkSpanReader::with_limit(1);
    let first = reader.read(&a, Agent::Claude).expect("spans");
    reader.read(&b, Agent::Claude).expect("spans");
    let reread = reader.read(&a, Agent::Claude).expect("spans");
    assert!(!Arc::ptr_eq(&first, &reread));

    let missing = dir.join("missing.jsonl");
    assert!(reader.read(&missing, Agent::Claude).is_err());
    fs::write(&missing, record(&at(0))).expect("the file appears");
    let recovered = reader.read(&missing, Agent::Claude).expect("spans");
    assert_eq!(recovered.as_slice(), [(base(), base() + 60_000)]);

    let garbage = file(
        &dir,
        "garbage.jsonl",
        &["garbage".to_string(), "{}".to_string()],
    );
    assert!(reader
        .read(&garbage, Agent::Claude)
        .expect("spans")
        .is_empty());
}

#[test]
fn reads_a_non_utf8_transcript_without_failing() {
    let dir = scratch("bytes");
    let path = dir.join("session.jsonl");
    let mut bytes = format!("{}\n", record(&at(0))).into_bytes();
    bytes.extend_from_slice(&[0xff, 0xfe, b'\n']);
    bytes.extend_from_slice(record(&at(2)).as_bytes());
    fs::write(&path, bytes).expect("a transcript with bad bytes");
    let spans = WorkSpanReader::new()
        .read(&path, Agent::Claude)
        .expect("spans");
    assert_eq!(spans.as_slice(), [(base(), base() + 2 * 60_000)]);
}
