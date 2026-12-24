//! A session file that grows is read only from where the last read stopped.
use dawsha_usage::agent::Agent;
use dawsha_usage::follow::{forget, read_usage};
use dawsha_usage::scan::{parse_usage_file, Candidate};
use dawsha_usage::state::Keep;
use std::io::Write;
use std::time::Duration;

fn record(id: usize, output: usize) -> String {
    format!(
        r#"{{"type":"assistant","timestamp":"2026-10-16T10:{:02}:00Z","sessionId":"s","cwd":"C:\\work","message":{{"id":"msg-{id}","usage":{{"input_tokens":10,"output_tokens":{output},"cache_read_input_tokens":5}}}}}}"#,
        id % 60
    ) + "\n"
}

#[test]
fn appended_bytes_only_are_read_with_the_totals_of_a_full_read_and_a_cut_file_starts_again() {
    let dir = std::env::temp_dir().join(format!("dawsha-usage-follow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let path = dir.join("session.jsonl");
    let first: String = (0..500).map(|id| record(id, 20)).collect();
    std::fs::write(&path, &first).expect("a log");
    let candidate = Candidate {
        agent: Agent::Claude,
        path: path.clone(),
        mtime_ms: 0,
        size: 0,
        cwd: None,
        session_id: None,
    };
    let (_, read) = read_usage(&candidate, None).expect("first read");
    assert_eq!((read.bytes, read.restarted), (first.len() as u64, true));
    assert_eq!(read_usage(&candidate, None).expect("unchanged").1.bytes, 0);

    // The same message written again with more tokens, a new one, and a half-written record.
    let more = record(499, 90) + &record(500, 7);
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("open the log");
    file.write_all(more.as_bytes()).expect("append");
    file.write_all(br#"{"type":"assistant","mess"#)
        .expect("append half a record");
    drop(file);
    let (grown, read) = read_usage(&candidate, None).expect("read after growth");
    assert_eq!((read.bytes, read.restarted), (more.len() as u64, false));
    assert_eq!(grown, parse_usage_file(&candidate).expect("a full read"));

    let short = record(900, 3);
    std::fs::write(&path, &short).expect("a shorter log");
    let (cut, read) = read_usage(&candidate, None).expect("read after the cut");
    assert_eq!((read.bytes, read.restarted), (short.len() as u64, true));
    assert_eq!(cut, parse_usage_file(&candidate).expect("a full read"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_restart_goes_on_from_the_kept_state_and_a_damaged_state_is_read_afresh() {
    let dir = std::env::temp_dir().join(format!("dawsha-usage-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let keep = Keep {
        dir: dir.join("log-state"),
        min_bytes: 0,
        every: Duration::ZERO,
    };
    let path = dir.join("session.jsonl");
    let first: String = (0..300).map(|id| record(id, 20)).collect();
    std::fs::write(&path, &first).expect("a log");
    let candidate = Candidate {
        agent: Agent::Claude,
        path: path.clone(),
        mtime_ms: 0,
        size: 0,
        cwd: None,
        session_id: None,
    };
    read_usage(&candidate, Some(&keep)).expect("first read");

    // After a restart only what was appended is read, and a message written again counts once.
    forget(&path);
    let more = record(299, 90) + &record(300, 7);
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("open the log");
    file.write_all(more.as_bytes()).expect("append");
    drop(file);
    let (resumed, read) = read_usage(&candidate, Some(&keep)).expect("read after a restart");
    assert_eq!((read.bytes, read.restarted), (more.len() as u64, false));
    assert_eq!(resumed, parse_usage_file(&candidate).expect("a full read"));

    // The state holds numbers, never a line of the log.
    let state = std::fs::read_dir(&keep.dir)
        .expect("the state folder")
        .flatten()
        .map(|entry| entry.path())
        .next()
        .expect("a state file");
    let bytes = std::fs::read(&state).expect("the state");
    assert!(!String::from_utf8_lossy(&bytes).contains("msg-"));

    // A damaged state is not trusted: the log is read from its start, with the same totals.
    forget(&path);
    let mut damaged = bytes.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 0xff;
    std::fs::write(&state, damaged).expect("damage the state");
    let (afresh, read) = read_usage(&candidate, Some(&keep)).expect("read with a damaged state");
    assert_eq!(read.bytes, (first.len() + more.len()) as u64);
    assert!(read.restarted);
    assert_eq!(afresh, resumed);

    // A log cut while the app was closed does not match its state and starts again.
    forget(&path);
    let short = record(900, 3);
    std::fs::write(&path, &short).expect("a shorter log");
    let (cut, read) = read_usage(&candidate, Some(&keep)).expect("read after the cut");
    assert_eq!((read.bytes, read.restarted), (short.len() as u64, true));
    assert_eq!(cut, parse_usage_file(&candidate).expect("a full read"));
    let _ = std::fs::remove_dir_all(dir);
}
