use dawsha_core::handshake::Credential;
use dawsha_core::ids::SessionId;
use dawsha_core::message::{decode, encode, Message, MessageError, TerminalEventData};
use dawsha_core::snapshot::{Cursor, Delta, Snapshot};

fn all() -> Vec<Message> {
    vec![
        Message::Hello {
            version: 1,
            credential: Credential([9u8; 32]),
        },
        Message::Welcome { generation: 4 },
        Message::Input {
            session: SessionId(3),
            bytes: b"ls\r".to_vec(),
        },
        Message::Resize {
            session: SessionId(3),
            cols: 120,
            rows: 40,
        },
        Message::Snapshot(Snapshot {
            session: SessionId(3),
            generation: 4,
            seq: 0,
            cols: 2,
            rows: 2,
            lines: vec!["مر".into(), String::new()],
            styles: vec![],
            cursor: Cursor { row: 1, col: 0 },
        }),
        Message::Delta(Delta {
            session: SessionId(3),
            generation: 4,
            seq: 1,
            rows: vec![(1, "x".into())],
            styles: vec![],
            cursor: Cursor { row: 1, col: 1 },
        }),
        Message::Exit {
            session: SessionId(3),
            code: Some(-1),
        },
        Message::Exit {
            session: SessionId(3),
            code: None,
        },
        Message::Bye,
        Message::Spawn {
            program: "cmd.exe".into(),
            args: vec!["/q".into(), "مرحبا".into()],
            cols: 80,
            rows: 24,
            cwd: "C:\\Work\\مشروع".into(),
        },
        Message::Kill {
            session: SessionId(3),
        },
        Message::SpawnAsk {
            request: 42,
            program: "cmd.exe".into(),
            args: vec!["/k".into(), "claude".into()],
            cols: 80,
            rows: 24,
            cwd: "C:\\work\\مشروع".into(),
        },
        Message::SpawnAskResult {
            request: 42,
            session: Some(SessionId(7)),
        },
        Message::SetRecordingPaused {
            session: SessionId(3),
            paused: true,
        },
        Message::RecordingPaused {
            session: SessionId(3),
            paused: None,
        },
        Message::RecordingPaused {
            session: SessionId(3),
            paused: Some(false),
        },
        Message::SetRecordingTitle {
            session: SessionId(3),
            title: "Arabic title: مرحبا".into(),
        },
        Message::RecordingTitleResult {
            session: SessionId(3),
            title: "New title".into(),
            error: Some("The recording ended.".into()),
        },
        Message::TerminalEvent {
            session: SessionId(3),
            event: TerminalEventData::CommandFinished {
                exit_code: 7,
                duration_ms: 125,
                command: "echo مرحبا".into(),
                folder: "C:\\Work".into(),
            },
        },
    ]
}

#[test]
fn every_message_round_trips() {
    for m in all() {
        let bytes = encode(&m);
        assert_eq!(decode(&bytes), Ok(m.clone()), "{m:?}");
    }
}

#[test]
fn each_kind_has_a_distinct_leading_tag() {
    let tags: Vec<u8> = all().iter().map(|m| encode(m)[0]).collect();
    assert_eq!(
        tags,
        vec![1, 2, 3, 4, 5, 6, 7, 7, 8, 9, 10, 22, 23, 24, 25, 25, 26, 27, 21]
    );
}

#[test]
fn unknown_tag_truncation_and_trailing_bytes_are_errors() {
    assert_eq!(decode(&[99]), Err(MessageError::UnknownTag(99)));
    assert_eq!(decode(&[]), Err(MessageError::Malformed));
    let mut bytes = encode(&Message::Welcome { generation: 1 });
    bytes.pop();
    assert_eq!(decode(&bytes), Err(MessageError::Malformed));
    let mut bytes = encode(&Message::Bye);
    bytes.push(0);
    assert_eq!(decode(&bytes), Err(MessageError::Malformed));
}

#[test]
fn snapshot_with_wrong_line_count_is_malformed() {
    let m = Message::Snapshot(Snapshot {
        session: SessionId(1),
        generation: 1,
        seq: 0,
        cols: 2,
        rows: 3,
        lines: vec!["a".into()],
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    });
    assert_eq!(decode(&encode(&m)), Err(MessageError::Malformed));
}

#[test]
fn info_round_trips() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::{decode, encode, Message};
    let m = Message::Info {
        session: SessionId(7),
        command: "cmd.exe /k claude".into(),
    };
    let bytes = encode(&m);
    assert_eq!(bytes[0], 11);
    assert_eq!(decode(&bytes), Ok(m));
}

#[test]
fn scroll_messages_round_trip_including_negative_lines() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::{decode, encode, Message};
    for m in [
        Message::Scroll {
            session: SessionId(3),
            lines: -5,
        },
        Message::Scroll {
            session: SessionId(3),
            lines: 40,
        },
        Message::Scrolled {
            session: SessionId(3),
            offset: 120,
        },
    ] {
        assert_eq!(decode(&encode(&m)), Ok(m));
    }
}

#[test]
fn styles_travel_with_snapshots_and_deltas() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::{decode, encode, Message};
    use dawsha_core::snapshot::{Cursor, Delta, Snapshot};
    use dawsha_core::style::{Color, Look, Run, BOLD};
    let red = Run {
        len: 3,
        look: Look {
            fg: Color::Indexed(1),
            bg: Color::Rgb(1, 2, 3),
            flags: BOLD,
        },
    };
    let snap = Snapshot {
        session: SessionId(1),
        generation: 2,
        seq: 3,
        cols: 10,
        rows: 2,
        lines: vec!["abc".into(), "d".into()],
        styles: vec![vec![red], vec![]],
        cursor: Cursor { row: 0, col: 0 },
    };
    let m = Message::Snapshot(snap);
    assert_eq!(decode(&encode(&m)), Ok(m));
    let d = Message::Delta(Delta {
        session: SessionId(1),
        generation: 2,
        seq: 4,
        rows: vec![(1, "xyz".into())],
        styles: vec![vec![red]],
        cursor: Cursor { row: 1, col: 3 },
    });
    assert_eq!(decode(&encode(&d)), Ok(d));
}

#[test]
fn more_style_rows_than_text_rows_are_rejected() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::{decode, encode, Message};
    use dawsha_core::snapshot::{Cursor, Delta};
    let d = Message::Delta(Delta {
        session: SessionId(1),
        generation: 2,
        seq: 4,
        rows: vec![],
        styles: vec![vec![], vec![]],
        cursor: Cursor { row: 0, col: 0 },
    });
    assert!(decode(&encode(&d)).is_err());
}

#[test]
fn notices_round_trip() {
    use dawsha_core::message::{decode, encode, Message};
    let m = Message::Notice {
        text: "Could not start agy: المجلد غير موجود".into(),
    };
    assert_eq!(decode(&encode(&m)), Ok(m));
}

#[test]
fn recording_control_messages_round_trip() {
    let messages = [
        Message::SetRecording {
            enabled: true,
            folder: "C:\\Users\\أحمد\\AppData\\Roaming\\Dawsha\\recordings".into(),
        },
        Message::SetRecording {
            enabled: false,
            folder: String::new(),
        },
        Message::ListRecordings,
        Message::DeleteRecordings {
            ids: vec!["2026-12-20/abc-1f".into(), "2026-12-19/xyz".into()],
        },
        Message::DeleteRecordings { ids: vec![] },
        Message::Deleted { removed: 2 },
        Message::TerminalEvent {
            session: SessionId(3),
            event: TerminalEventData::CommandFinished {
                exit_code: 7,
                duration_ms: 125,
                command: "echo مرحبا".into(),
                folder: "C:\\Work".into(),
            },
        },
    ];
    for m in messages {
        assert_eq!(decode(&encode(&m)), Ok(m.clone()), "{m:?}");
    }
    assert_eq!(encode(&Message::ListRecordings), vec![16]);
}

#[test]
fn recording_tags_are_distinct_and_follow_the_existing_ones() {
    let tags: Vec<u8> = [
        Message::SetRecording {
            enabled: true,
            folder: String::new(),
        },
        Message::ListRecordings,
        Message::Recordings { entries: vec![] },
        Message::DeleteRecordings { ids: vec![] },
        Message::Deleted { removed: 0 },
    ]
    .iter()
    .map(|m| encode(m)[0])
    .collect();
    assert_eq!(tags, vec![15, 16, 17, 18, 19]);
}

#[test]
fn recordings_list_round_trips_with_open_and_finished_entries() {
    use dawsha_core::recording::RecordingEntry;
    let entries = vec![
        RecordingEntry {
            id: "2026-12-20/s1-1a".into(),
            title: "مشروع الفاتورة".into(),
            project_name: "Dawsha".into(),
            agent: "claude".into(),
            cwd: "C:\\Work\\dawsha".into(),
            started_at: 1_766_200_000_000,
            ended_at: None,
            bytes: 4096,
            live: true,
        },
        RecordingEntry {
            id: "2026-12-19/s2-0".into(),
            title: String::new(),
            project_name: String::new(),
            agent: "shell".into(),
            cwd: String::new(),
            started_at: -5,
            ended_at: Some(0),
            bytes: 0,
            live: false,
        },
    ];
    let m = Message::Recordings { entries };
    assert_eq!(decode(&encode(&m)), Ok(m.clone()));
    let mut bytes = encode(&m);
    bytes.pop();
    assert_eq!(decode(&bytes), Err(MessageError::Malformed));
}

#[test]
fn recordings_list_with_a_hostile_count_is_rejected() {
    let bytes = vec![17, 0xff, 0xff, 0xff, 0xff];
    assert_eq!(decode(&bytes), Err(MessageError::Malformed));
    let bytes = vec![18, 0xff, 0xff, 0xff, 0xff];
    assert_eq!(decode(&bytes), Err(MessageError::Malformed));
}

#[test]
fn started_round_trips_with_its_pid_start_time_and_folder() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::{decode, encode, Message};
    for m in [
        Message::Started {
            session: SessionId(7),
            pid: 4321,
            started_at: 1_770_000_000_123,
            cwd: "C:\\Work\\مشروع".into(),
        },
        Message::Started {
            session: SessionId(8),
            pid: 0,
            started_at: 0,
            cwd: String::new(),
        },
    ] {
        let bytes = encode(&m);
        assert_eq!(bytes[0], 20);
        assert_eq!(decode(&bytes), Ok(m));
    }
}

#[test]
fn started_truncated_or_with_trailing_bytes_is_malformed() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::{decode, encode, Message, MessageError};
    let m = Message::Started {
        session: SessionId(7),
        pid: 9,
        started_at: 5,
        cwd: "C:\\x".into(),
    };
    let mut bytes = encode(&m);
    bytes.pop();
    assert_eq!(decode(&bytes), Err(MessageError::Malformed));
    let mut bytes = encode(&m);
    bytes.push(0);
    assert_eq!(decode(&bytes), Err(MessageError::Malformed));
}

#[test]
fn an_older_supervisor_reads_the_window_features_as_a_message_it_knows() {
    let told = dawsha_core::message::window_features(true, 8, 17);
    let bytes = dawsha_core::message::encode(&told);
    assert_eq!(
        bytes.first(),
        Some(&2),
        "a Welcome, which old supervisors ignore"
    );
    let dawsha_core::message::Message::Welcome { generation } = told else {
        panic!("features travel in a Welcome");
    };
    assert_eq!(
        dawsha_core::message::read_features(generation),
        Some((true, 8, 17))
    );
    assert_eq!(dawsha_core::message::read_features(7), None);
}
