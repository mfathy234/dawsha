//! Shared fixtures for the transcript tests.
#![allow(dead_code)]

use dawsha_recap::transcript::{Entry, TranscriptDoc};

pub fn doc() -> TranscriptDoc {
    TranscriptDoc {
        title: "Add dark mode toggle".to_string(),
        agent: "Claude".to_string(),
        model: Some("claude-opus-5-5".to_string()),
        project: "acme-web".to_string(),
        folder: "C:\\work\\acme-web".to_string(),
        session_id: Some("abc-123".to_string()),
        started_at: Some(stamp("2026-10-08T09:12:00.000Z")),
        ended_at: Some(stamp("2026-10-08T09:30:00.000Z")),
        entries: vec![
            Entry::User("Add a dark mode toggle".to_string()),
            Entry::Assistant("Looking at it.".to_string()),
            Entry::Tool {
                name: "Read".to_string(),
                arg: "src/settings.ts".to_string(),
            },
        ],
        scrollback: None,
        changes: None,
    }
}

pub fn stamp(text: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(text)
        .expect("an RFC 3339 time")
        .timestamp_millis()
}

pub fn tool(name: &str, arg: &str) -> Entry {
    Entry::Tool {
        name: name.to_string(),
        arg: arg.to_string(),
    }
}
