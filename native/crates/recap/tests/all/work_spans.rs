//! Ported from tests/unit/workSpans.test.ts: active spans read from a transcript's timestamps, with a cache keyed by size and modified time.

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
