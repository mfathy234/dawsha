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

#[test]
fn the_pull_request_a_session_opened_is_read_from_its_log() {
    let call = |id: &str, command: &str| {
        serde_json::json!({"type": "assistant", "timestamp": "2026-12-27T10:00:00Z", "cwd": r"C:\work\app",
            "message": {"content": [{"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}]}})
    };
    let result = |id: &str, text: &str| {
        serde_json::json!({"type": "user", "timestamp": "2026-12-27T10:00:05Z",
            "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": text}]}})
    };
    let create = call(
        "a",
        "git push -u origin fix/1\ngh pr create --repo acme/app --base main --head fix/1 --title \"Fix\" --body-file x.md",
    );
    let opened = [
        create,
        result(
            "a",
            "remote: https://github.com/acme/app/pull/new/fix/1\nhttps://github.com/acme/app/pull/87",
        ),
    ];
    let log = |lines: &[serde_json::Value]| {
        lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>()
    };
    let read = |text: &str| dawsha_desktop::chat_log::opened_pull(LogAgent::Claude, text);
    assert_eq!(
        read(&log(&opened)).as_deref(),
        Some("https://github.com/acme/app/pull/87")
    );
    // One it only talks about is not its own.
    let looked = [
        call("b", "gh pr view 4 --repo acme/app"),
        result("b", "url: https://github.com/acme/app/pull/4"),
    ];
    assert_eq!(read(&log(&looked)), None);
}
