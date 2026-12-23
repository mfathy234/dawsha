//! Window messages and view reachability for recordings and replay.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::recording::RecordingEntry;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::settings::Settings;

fn window() -> App {
    App::new(None, String::new(), Settings::default())
}

#[test]
fn deleting_a_recording_needs_a_confirmation_that_names_it() {
    let mut app = window();
    let _ = update(
        &mut app,
        Msg::AskDeleteRecording {
            id: "2026-12-21/build".into(),
            title: "Build".into(),
        },
    );
    let pending = app
        .panel
        .recordings
        .confirm
        .clone()
        .expect("the question is open");
    assert_eq!(pending.title, "Build");
    assert!(app.unsent.is_empty(), "asking deletes nothing");
    let _ = update(&mut app, Msg::CancelDeleteRecording);
    assert!(app.panel.recordings.confirm.is_none());
    let _ = update(&mut app, Msg::ConfirmDeleteRecording);
    assert!(
        app.unsent.is_empty(),
        "a cancelled or unasked delete sends nothing"
    );
}

#[test]
fn a_confirmed_delete_sends_the_one_recording() {
    let mut app = window();
    let _ = update(
        &mut app,
        Msg::AskDeleteRecording {
            id: "2026-12-21/build".into(),
            title: "Build".into(),
        },
    );
    let _ = update(&mut app, Msg::ConfirmDeleteRecording);
    assert_eq!(
        app.unsent,
        vec![Message::DeleteRecordings {
            ids: vec!["2026-12-21/build".into()]
        }]
    );
    assert!(app.panel.recordings.confirm.is_none());
}

fn entry(id: &str, live: bool) -> RecordingEntry {
    RecordingEntry {
        id: id.into(),
        title: id.into(),
        project_name: "Project".into(),
        agent: "codex".into(),
        cwd: r"C:\work\project".into(),
        started_at: 1_700_000_000_000,
        ended_at: (!live).then_some(1_700_000_001_000),
        bytes: 128,
        live,
    }
}

#[test]
fn replay_load_message_builds_a_window_model_and_ignores_late_results() {
    let mut app = window();
    app.panel.recordings.entries = Some(vec![entry("2026-12-21/one", false)]);
    let _ = update(&mut app, Msg::ReadRecording("2026-12-21/one".into()));
    let request = app.recording_request;
    let _ = update(&mut app, Msg::CloseRecordingReplay);
    let _ = update(
        &mut app,
        Msg::RecordingLoaded(
            "2026-12-21/one".into(),
            request,
            dawsha_desktop::recording_replay::Replay::parse(
                "2026-12-21/one".into(),
                "one".into(),
                "codex".into(),
                "{\"version\":2,\"width\":30,\"height\":5}\n[0.01,\"o\",\"hello\"]",
            ),
        ),
    );
    assert!(
        app.recording_replay.is_none(),
        "closed replay ignores its late read"
    );

    let _ = update(&mut app, Msg::ReadRecording("2026-12-21/one".into()));
    let request = app.recording_request;
    let _ = update(
        &mut app,
        Msg::RecordingLoaded(
            "2026-12-21/one".into(),
            request,
            dawsha_desktop::recording_replay::Replay::parse(
                "2026-12-21/one".into(),
                "one".into(),
                "codex".into(),
                "{\"version\":2,\"width\":30,\"height\":5}\n[0.01,\"o\",\"hello\"]",
            ),
        ),
    );
    let replay = app.recording_replay.as_ref().expect("replay is open");
    assert_eq!(replay.title, "2026-12-21/one");
    assert_eq!(replay.agent, "codex");
    assert_eq!(replay.total_ms, 10.0);
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
}

#[test]
fn replay_caps_damaged_header_dimensions_to_electron_limits() {
    let cast = "{\"version\":2,\"width\":65535,\"height\":65535}\n[0,\"o\",\"hello\"]";
    let parsed = dawsha_desktop::recording_replay::Replay::parse(
        "2026-12-21/dimensions".into(),
        "dimensions".into(),
        "shell".into(),
        cast,
    )
    .expect("cast parses");
    let replay = dawsha_desktop::recording_replay::Replay::from_parsed(
        "2026-12-21/dimensions".into(),
        "dimensions".into(),
        "shell".into(),
        parsed,
    );
    let snapshot = replay.snapshot();
    assert_eq!(snapshot.cols, 1_000);
    assert_eq!(snapshot.rows, 500);
}

#[test]
fn recording_title_write_stays_in_a_temp_root_and_keeps_arabic() {
    let root = std::env::temp_dir().join(format!(
        "dawsha-native-{}-recording-title",
        std::process::id()
    ));
    let id = "2026-12-21/term-a";
    let folder = root.join("2026-12-21");
    std::fs::create_dir_all(&folder).expect("temporary recording folder is created");
    let meta = dawsha_recordings::format::RecordingMeta {
        id: id.into(),
        terminal_id: "term-a".into(),
        project_id: None,
        project_name: "Project".into(),
        agent: "codex".into(),
        title: "Before".into(),
        cwd: r"C:\work\project".into(),
        started_at: 1_700_000_000_000,
        ended_at: Some(1_700_000_001_000),
        exit_code: Some(0),
        end_reason: None,
        cols: 80,
        rows: 24,
    };
    std::fs::write(folder.join("term-a.json"), meta.to_json())
        .expect("temporary recording details are written");

    let title = dawsha_desktop::app::write_recording_title(&root, id, "جلسة جديدة")
        .expect("the title stays Unicode");
    let raw = std::fs::read_to_string(folder.join("term-a.json"))
        .expect("temporary recording details are readable");
    let saved = dawsha_recordings::format::RecordingMeta::from_json(&raw, id)
        .expect("saved recording details parse");
    assert_eq!(title, "جلسة جديدة");
    assert_eq!(saved.title, title);
    assert_eq!(saved.project_name, "Project");
    assert_eq!(saved.exit_code, Some(0));
    assert_eq!(saved.started_at, 1_700_000_000_000);
    assert!(!folder.join("term-a.json.tmp").exists());
    assert!(
        dawsha_desktop::app::write_recording_title(&root, r"..\2026-12-21\term-a", "escape")
            .is_err()
    );
}

#[test]
fn bulk_delete_names_count_and_sends_only_stopped_recordings_after_confirmation() {
    let mut app = window();
    app.panel.recordings.entries = Some(vec![
        entry("2026-12-21/stopped", false),
        entry("2026-12-21/live", true),
    ]);
    let _ = update(&mut app, Msg::AskDeleteAllRecordings);
    assert_eq!(app.panel.recordings.confirm_all_count, Some(1));
    assert!(app.unsent.is_empty(), "asking deletes nothing");
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
    let _ = update(&mut app, Msg::ConfirmDeleteAllRecordings);
    assert_eq!(
        app.unsent,
        vec![Message::DeleteRecordings {
            ids: vec!["2026-12-21/stopped".into()]
        }]
    );
    assert!(app.panel.recordings.delete_all_pending);
    let _ = update(&mut app, Msg::CancelDeleteAllRecordings);
    assert!(app.panel.recordings.delete_all_pending);
    apply(&mut app, Message::Deleted { removed: 1 });
    assert!(!app.panel.recordings.delete_all_pending);
    assert_eq!(app.status, "Deleted 1 recording.");
}

#[test]
fn bulk_delete_reports_partial_failure_and_clears_a_missing_reply() {
    let mut app = window();
    app.panel.recordings.entries = Some(vec![
        entry("2026-12-21/one", false),
        entry("2026-12-21/two", false),
    ]);
    let _ = update(&mut app, Msg::AskDeleteAllRecordings);
    assert_eq!(app.panel.recordings.confirm_all_count, Some(2));
    let _ = update(&mut app, Msg::ConfirmDeleteAllRecordings);
    apply(&mut app, Message::Deleted { removed: 1 });
    assert_eq!(
        app.status,
        "Deleted 1 of 2 recordings; some could not be deleted."
    );
    assert!(!app.panel.recordings.delete_all_pending);

    let _ = update(&mut app, Msg::AskDeleteAllRecordings);
    let _ = update(&mut app, Msg::ConfirmDeleteAllRecordings);
    app.panel.recordings.delete_all_deadline = Some(std::time::Instant::now());
    let _ = update(&mut app, Msg::Tick);
    assert!(!app.panel.recordings.delete_all_pending);
    assert_eq!(
        app.status,
        "The supervisor did not confirm the recording deletion."
    );
}

#[test]
fn live_recording_window_controls_send_pause_and_title_requests() {
    let mut app = window();
    let id = "2026-12-21/42";
    app.panel.recordings.entries = Some(vec![entry(id, true)]);
    let _ = update(&mut app, Msg::SetRecordingPaused(SessionId(42), true));
    assert_eq!(
        app.unsent.pop(),
        Some(Message::SetRecordingPaused {
            session: SessionId(42),
            paused: true
        })
    );
    apply(
        &mut app,
        Message::RecordingPaused {
            session: SessionId(42),
            paused: Some(true),
        },
    );
    assert_eq!(app.recording_paused.get(&SessionId(42)), Some(&true));
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }

    let parsed = dawsha_desktop::recording_replay::Replay::parse(
        id.into(),
        "Old title".into(),
        "codex".into(),
        "{\"version\":2,\"width\":30,\"height\":5}\n[0.01,\"o\",\"live\"]",
    )
    .expect("cast parses");
    app.recording_replay = Some(dawsha_desktop::recording_replay::Replay::from_parsed(
        id.into(),
        "Old title".into(),
        "codex".into(),
        parsed,
    ));
    let _ = update(&mut app, Msg::RecordingTitleInput("New live title".into()));
    let _ = update(&mut app, Msg::SaveRecordingTitle);
    assert_eq!(
        app.unsent.pop(),
        Some(Message::SetRecordingTitle {
            session: SessionId(42),
            title: "New live title".into()
        })
    );
    apply(
        &mut app,
        Message::RecordingTitleResult {
            session: SessionId(42),
            title: "New live title".into(),
            error: None,
        },
    );
    assert_eq!(
        app.recording_replay
            .as_ref()
            .map(|replay| replay.title.as_str()),
        Some("New live title")
    );
    assert_eq!(
        app.panel
            .recordings
            .entries
            .as_ref()
            .map(|entries| entries[0].title.as_str()),
        Some("New live title")
    );
}
