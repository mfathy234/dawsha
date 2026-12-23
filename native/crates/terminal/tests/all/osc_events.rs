//! OSC events are split safely across PTY reads and retain command metadata from shell integration.

use dawsha_terminal::osc::{OscEvent, OscParser};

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
fn a_directory_on_a_network_share_is_never_reported() {
    // Opening such a folder would make Windows send the login proof to that host.
    for uri in [
        "//host/share",
        "%2F%2Fhost/share",
        "/%2Fhost/share",
        "%5C%5Chost%5Cshare",
        "/%5C%5Chost%5Cshare",
        r"\\host\share",
        r"/\host/share",
        "%5C%5C%3F%5CUNC%5Chost%5Cshare",
        "%5C%5C.%5Cpipe%5Cx",
        "localhost//host/share",
        "localhost%5C%5Chost%5Cshare",
    ] {
        let mut parser = OscParser::default();
        let sequence = format!("\x1b]7;file://{uri}\x07");
        assert!(parser.feed(sequence.as_bytes()).is_empty(), "{uri}");
    }
}

#[test]
fn an_unfinished_marker_neither_stops_the_recording_nor_grows() {
    let mut printed = b"\x1b]133;D".to_vec();
    printed.resize(printed.len() + 1024 * 1024, b'x');
    let mut held = Vec::new();
    let mut recorded = Vec::new();
    for read in printed.chunks(512) {
        held.extend_from_slice(read);
        let (safe, pending) = dawsha_terminal::osc::strip_command_sequences_pending(&held);
        recorded.extend(safe);
        held = pending;
        assert!(held.len() <= 13_000, "held {} bytes", held.len());
    }
    recorded.extend(dawsha_terminal::osc::held_for_recording(held));
    assert_eq!(recorded, printed);
}
