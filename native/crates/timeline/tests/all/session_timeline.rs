//! Tests for the session timeline reader: events follow a growing log, and whole-log parsing for search.

use dawsha_timeline::log_tail::{LogAgent, LogRequest, LogResult};
use dawsha_timeline::session_timeline::timeline_tail;
use dawsha_timeline::timeline::TimelineKind;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

fn record(text: &str) -> String {
    format!(
        "{}\n",
        json!({ "type": "user", "timestamp": "2026-10-08T09:00:00.000Z", "message": { "content": text } })
    )
}

fn request(version: Option<&str>) -> LogRequest {
    LogRequest {
        agent: LogAgent::Claude,
        session_id: Some("s1".into()),
        folder: String::new(),
        version: version.map(String::from),
    }
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-timeline-{}-{tag}", std::process::id()));
    fs::create_dir_all(&dir).ok();
    dir
}

#[test]
fn the_timeline_reader_adds_only_the_new_events_as_the_log_grows() {
    let dir = scratch("reader");
    let path: &Path = &dir.join("s1.jsonl");
    fs::write(path, record("first prompt")).ok();
    let target = path.to_path_buf();
    let mut tail = timeline_tail(move |_| Some(target.clone()));
    let first = tail.read(&request(None), None);
    let LogResult::Loaded { value, version, .. } = first else {
        fs::remove_dir_all(&dir).ok();
        panic!("expected the first read to load the log");
    };
    assert_eq!(value.len(), 1);
    assert_eq!(value[0].kind, TimelineKind::Prompt);
    assert_eq!(
        tail.read(&request(Some(&version)), None),
        LogResult::Unchanged
    );
    fs::OpenOptions::new()
        .append(true)
        .open(path)
        .and_then(|mut file| {
            std::io::Write::write_all(&mut file, record("second prompt").as_bytes())
        })
        .ok();
    let grown = tail.read(&request(Some(&version)), None);
    fs::remove_dir_all(&dir).ok();
    let LogResult::Loaded { value, .. } = grown else {
        panic!("expected the grown log to load");
    };
    assert_eq!(
        value
            .iter()
            .map(|event| event.text.as_str())
            .collect::<Vec<_>>(),
        vec!["first prompt", "second prompt"]
    );
}
