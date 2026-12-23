use dawsha_desktop::app::todo_feed::{read_cached, CachedLog};
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use std::cell::Cell;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

fn request() -> LogRequest {
    LogRequest {
        agent: LogAgent::Claude,
        session_id: Some("session-1".into()),
        folder: r"C:\work\مشروع".into(),
        version: None,
    }
}

fn read_entry() -> CachedLog {
    read_cached(
        request(),
        PathBuf::from(r"C:\logs\session.jsonl"),
        100,
        Some(UNIX_EPOCH + std::time::Duration::from_secs(1)),
        None,
        |_| Ok((None, Vec::new())),
    )
    .expect("log is parsed")
}

#[test]
fn a_changed_size_or_time_reads_the_tail_again() {
    let previous = read_entry();
    for (size, modified) in [
        (101, Some(UNIX_EPOCH + std::time::Duration::from_secs(1))),
        (100, Some(UNIX_EPOCH + std::time::Duration::from_secs(2))),
    ] {
        let calls = Cell::new(0);
        let result = read_cached(
            request(),
            PathBuf::from(r"C:\logs\session.jsonl"),
            size,
            modified,
            Some(&previous),
            |_| {
                calls.set(calls.get() + 1);
                Ok((None, Vec::new()))
            },
        );
        assert!(result.is_ok());
        assert_eq!(calls.get(), 1);
    }
}
