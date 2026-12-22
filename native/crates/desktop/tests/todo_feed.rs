use dawsha_desktop::app::todo_feed::should_announce_done;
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
fn an_unchanged_log_does_not_call_the_reader_again() {
    let previous = read_entry();
    let calls = Cell::new(0);
    let result = read_cached(
        request(),
        PathBuf::from(r"C:\logs\session.jsonl"),
        100,
        Some(UNIX_EPOCH + std::time::Duration::from_secs(1)),
        Some(&previous),
        |_| {
            calls.set(calls.get() + 1);
            Err("reader should not run".into())
        },
    );
    assert!(result.is_ok());
    assert_eq!(calls.get(), 0);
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

#[test]
fn a_completed_turn_uses_its_turn_notice_without_a_second_todo_notice() {
    assert!(!should_announce_done(false, false, false));
    assert!(!should_announce_done(false, true, false));
    assert!(should_announce_done(true, false, false));
    assert!(!should_announce_done(true, true, true));
}
