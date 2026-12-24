//! Active spans read from a transcript's timestamps, with a cache keyed by size and modified time.

use chrono::{DateTime, SecondsFormat, Utc};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_spans::WorkSpanReader;
use std::fs::{self};
use std::path::{Path, PathBuf};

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
fn a_grown_transcript_is_read_from_where_it_stopped_and_a_cut_one_from_its_start() {
    use std::io::Write;
    let dir = scratch("grown");
    let record =
        |minute: i64| format!(r#"{{"timestamp":"{}","content":"made up"}}"#, at(minute)) + "\n";
    let first: String = [0, 3, 40].into_iter().map(record).collect();
    let path = dir.join("session.jsonl");
    fs::write(&path, &first).expect("a transcript file");
    let reader = WorkSpanReader::new();
    reader.read(&path, Agent::Claude).expect("spans");
    assert_eq!(reader.bytes_read(), first.len() as u64);

    // Later work, a time that joins the two earlier spans, and a half-written record.
    let more: String = [44, 90, 20, 8, 13, 17, 25, 30, 35]
        .into_iter()
        .map(record)
        .collect();
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("open");
    file.write_all(more.as_bytes()).expect("append");
    file.write_all(br#"{"timestamp":"2026-10-1"#)
        .expect("append half a record");
    drop(file);
    let grown = reader
        .read(&path, Agent::Claude)
        .expect("spans after growth");
    assert_eq!(reader.bytes_read(), (first.len() + more.len()) as u64);
    let fresh = WorkSpanReader::new()
        .read(&path, Agent::Claude)
        .expect("a full read");
    assert_eq!(grown, fresh);
    assert_eq!(
        grown.as_slice(),
        [
            (base(), base() + 44 * 60_000),
            (base() + 90 * 60_000, base() + 91 * 60_000)
        ]
    );

    let short = record(200);
    fs::write(&path, &short).expect("a shorter transcript");
    let cut = reader
        .read(&path, Agent::Claude)
        .expect("spans after the cut");
    assert_eq!(
        cut.as_slice(),
        [(base() + 200 * 60_000, base() + 201 * 60_000)]
    );
    assert_eq!(
        reader.bytes_read(),
        (first.len() + more.len() + short.len()) as u64
    );
}

#[test]
fn a_restart_goes_on_from_the_kept_spans_and_a_damaged_state_is_read_afresh() {
    use dawsha_usage::state::Keep;
    use std::io::Write;
    let dir = scratch("kept");
    let keep = Keep {
        dir: dir.join("log-state"),
        min_bytes: 0,
        every: std::time::Duration::ZERO,
    };
    let reader = || WorkSpanReader::new().with_keep(keep.clone());
    let record =
        |minute: i64| format!(r#"{{"timestamp":"{}","content":"made up"}}"#, at(minute)) + "\n";
    let first: String = [0, 3, 40].into_iter().map(record).collect();
    let path = dir.join("session.jsonl");
    fs::write(&path, &first).expect("a transcript file");
    reader().read(&path, Agent::Claude).expect("spans");

    // A new reader, as after a restart, reads only what was appended; 43 goes on the open span.
    let more: String = [43, 20, 90].into_iter().map(record).collect();
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("open");
    file.write_all(more.as_bytes()).expect("append");
    drop(file);
    let restarted = reader();
    let resumed = restarted.read(&path, Agent::Claude).expect("spans");
    assert_eq!(restarted.bytes_read(), more.len() as u64);
    let fresh = WorkSpanReader::new()
        .read(&path, Agent::Claude)
        .expect("a full read");
    assert_eq!(resumed, fresh);

    let state = fs::read_dir(&keep.dir)
        .expect("the state folder")
        .flatten()
        .map(|entry| entry.path())
        .next()
        .expect("a state file");
    let mut bytes = fs::read(&state).expect("the state");
    assert!(!String::from_utf8_lossy(&bytes).contains("made up"));
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    fs::write(&state, bytes).expect("damage the state");
    let afresh = reader();
    assert_eq!(afresh.read(&path, Agent::Claude).expect("spans"), fresh);
    assert_eq!(afresh.bytes_read(), (first.len() + more.len()) as u64);
}
