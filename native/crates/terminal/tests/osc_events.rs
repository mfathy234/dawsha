//! OSC events are split safely across PTY reads and retain command metadata from shell integration.

use dawsha_terminal::osc::{OscEvent, OscParser};

#[test]
fn progress_and_command_end_are_reported_across_chunks() {
    let mut parser = OscParser::default();
    let progress = parser.feed(b"text\x1b]9;4;1;42\x07\x1b]133;D;7;125");
    assert_eq!(
        progress,
        vec![OscEvent::Progress {
            state: 1,
            percent: 42
        }]
    );
    let events = parser.feed(";ZWNobyDZhdix2K3YqNin;Qzovd29yaw==\x07".as_bytes());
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
