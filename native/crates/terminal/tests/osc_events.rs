//! OSC events are split safely across PTY reads and retain command metadata from shell integration.

use dawsha_terminal::osc::{OscEvent, OscParser};

#[test]
fn progress_and_command_end_are_reported_across_chunks() {
    let mut parser = OscParser::with_secret("test-secret");
    let progress = parser.feed(b"text\x1b]9;4;1;42\x07\x1b]133;D;7;125");
    assert_eq!(
        progress,
        vec![OscEvent::Progress {
            state: 1,
            percent: 42
        }]
    );
    let events = parser.feed(";ZWNobyDZhdix2K3YqNin;Qzovd29yaw==;test-secret\x07".as_bytes());
    assert_eq!(
        events[0],
        OscEvent::CommandFinished {
            exit_code: 7,
            duration_ms: 125,
            command: "echo مرحبا".into(),
            folder: "C:/work".into(),
        }
    );
}

#[test]
fn malformed_and_oversized_sequences_are_ignored() {
    let mut parser = OscParser::default();
    let oversized = format!("\x1b]133;D;0;0;{};C:/x\x07", "a".repeat(13_000));
    assert!(parser.feed(oversized.as_bytes()).is_empty());
    assert!(parser
        .feed(b"\x1b]9;4;1;101\x07\x1b]133;D;x;0;YQ==;C:/x\x07")
        .is_empty());
}

#[test]
fn command_completion_requires_the_session_secret_and_is_removed_from_recordings() {
    let mut parser = OscParser::with_secret("session-key");
    let forged = b"\x1b]133;D;0;5;ZWNobyBoaQ==;Qzovd29yaw==;wrong-key\x07";
    assert!(parser.feed(forged).is_empty());

    let trusted = b"before\x1b]133;D;0;5;ZWNobyBoaQ==;Qzovd29yaw==;session-key\x07after";
    assert_eq!(
        parser.feed(trusted),
        vec![OscEvent::CommandFinished {
            exit_code: 0,
            duration_ms: 5,
            command: "echo hi".into(),
            folder: "C:/work".into(),
        }]
    );
    assert_eq!(
        dawsha_terminal::osc::strip_command_sequences(trusted),
        b"beforeafter"
    );
    let debug = format!("{parser:?}");
    assert!(!debug.contains("session-key"));
}

#[test]
fn directory_and_indeterminate_progress_match_electron_sequences() {
    let mut parser = OscParser::default();
    let events =
        parser.feed(b"\x1b]7;file:///C:/Work/%D9%85%D8%B4%D8%B1%D9%88%D8%B9\x07\x1b]9;4;3\x07");
    assert_eq!(
        events,
        vec![
            OscEvent::Directory("C:/Work/مشروع".into()),
            OscEvent::Progress {
                state: 3,
                percent: 0
            },
        ]
    );
}
