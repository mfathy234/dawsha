//! Window messages and view reachability for recordings and replay.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::recording::RecordingEntry;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::recordings::{
    set_recording_message, size_text, supervisor_records, unavailable_note, RESTART_NOTE,
};
use dawsha_desktop::settings::Settings;

fn window() -> App {
    App::new(None, String::new(), Settings::default())
}

#[test]
fn an_older_supervisor_disables_recording_with_the_restart_note() {
    assert!(!supervisor_records(false));
    assert_eq!(
        unavailable_note(false),
        Some("Restart the background service to use recordings.")
    );
    assert_eq!(
        RESTART_NOTE,
        "Restart the background service to use recordings."
    );
    assert_eq!(unavailable_note(true), None);
}

#[test]
fn turning_recording_on_is_refused_for_an_older_supervisor() {
    let mut app = window();
    let _ = update(&mut app, Msg::SetRecordSessions(true));
    assert_eq!(app.status, RESTART_NOTE);
    assert!(!app.settings.record_sessions);
    assert!(
        app.unsent.is_empty(),
        "no recording message is sent to an older supervisor"
    );
}

#[test]
fn the_recording_message_leaves_the_folder_empty_for_the_electron_folder() {
    assert_eq!(
        set_recording_message(true),
        Message::SetRecording {
            enabled: true,
            folder: String::new()
        }
    );
}

#[test]
fn recording_sizes_read_in_bytes_kilobytes_and_megabytes() {
    assert_eq!(size_text(0), "0 B");
    assert_eq!(size_text(1023), "1023 B");
    assert_eq!(size_text(1536), "1.5 KB");
    assert_eq!(size_text(3 * 1024 * 1024), "3.0 MB");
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

#[test]
fn the_recordings_list_from_the_supervisor_replaces_the_tab_data() {
    let mut app = window();
    apply(
        &mut app,
        Message::Recordings {
            entries: Vec::new(),
        },
    );
    assert_eq!(app.panel.recordings.entries.as_ref().map(Vec::len), Some(0));
}

#[test]
fn a_late_delete_all_reply_refreshes_the_recording_list() {
    let mut app = window();
    apply(&mut app, Message::Deleted { removed: 3 });
    assert_eq!(app.unsent, vec![Message::ListRecordings]);
    assert!(!app.status.contains("confirmation expired"));
    assert!(!app.status.contains("invalid recording count"));
}

#[test]
fn recording_pause_state_from_the_supervisor_updates_the_window() {
    let mut app = window();
    apply(
        &mut app,
        Message::RecordingPaused {
            session: SessionId(7),
            paused: Some(true),
        },
    );
    assert_eq!(app.recording_paused.get(&SessionId(7)), Some(&true));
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

fn recording_loaded(app: &mut App, id: &str) {
    app.recording_replay_request = Some((id.into(), 0));
    let cast = "{\"version\":2,\"width\":30,\"height\":5}\n[0.01,\"o\",\"hello\"]";
    let replay = dawsha_desktop::recording_replay::Replay::parse(
        id.into(),
        "2026-12-21/one".into(),
        "codex".into(),
        cast,
    )
    .expect("cast parses");
    let _ = update(
        app,
        Msg::RecordingLoaded("2026-12-21/one".into(), 0, Ok(replay)),
    );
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
fn replay_play_message_controls_and_advances_the_recording() {
    let mut app = window();
    recording_loaded(&mut app, "2026-12-21/one");
    let _ = update(&mut app, Msg::SetReplayPlaying(true));
    assert!(app
        .recording_replay
        .as_ref()
        .is_some_and(|replay| replay.playing));
    std::thread::sleep(std::time::Duration::from_millis(20));
    let _ = update(&mut app, Msg::Tick);
    let replay = app.recording_replay.as_ref().expect("replay remains open");
    assert!(!replay.playing);
    assert!(replay
        .snapshot()
        .lines
        .iter()
        .any(|line| line.contains("hello")));
    let _ = update(&mut app, Msg::SetReplayPlaying(true));
    assert_eq!(
        app.recording_replay
            .as_ref()
            .map(|replay| replay.position_ms),
        Some(0.0),
        "play after the end starts the recording again"
    );
    let _ = update(&mut app, Msg::SetReplayPlaying(false));
    assert!(!app
        .recording_replay
        .as_ref()
        .is_some_and(|replay| replay.playing));
}

#[test]
fn replay_search_is_reachable_on_the_full_page_and_jumps_to_a_match() {
    let mut app = window();
    recording_loaded(&mut app, "2026-12-21/one");
    app.panel.recordings.entries = Some(vec![entry("2026-12-21/one", false)]);
    let _ = update(&mut app, Msg::ReplaySearch("hello".into()));
    let found = app
        .recording_replay
        .as_ref()
        .expect("replay is open")
        .searcher()("hello");
    let request = app.replay_search_request;
    let _ = update(&mut app, Msg::ReplaySearched(request, found));
    assert_eq!(app.replay_search_hits.len(), 1);
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
    let target = app.replay_search_hits[0].at_ms;
    let _ = update(&mut app, Msg::ReplaySearchAt(target));
    assert_eq!(
        app.recording_seek_target
            .as_ref()
            .map(|seek| seek.pending().1),
        Some(target)
    );
}

#[test]
fn replay_window_seeks_changes_speed_skips_idle_and_exposes_markers() {
    let mut app = window();
    let cast = concat!(
        "{\"version\":2,\"width\":30,\"height\":5}\n",
        "[0,\"o\",\"first\\r\\n\"]\n",
        "[0.01,\"m\",\"prompt\"]\n",
        "[100,\"o\",\"last\\r\\n\"]"
    );
    let mut parsed = dawsha_desktop::recording_replay::Replay::parse(
        "2026-12-21/one".into(),
        "one".into(),
        "codex".into(),
        cast,
    )
    .expect("cast parses");
    parsed.extend_duration(120_000.0);
    let replay = dawsha_desktop::recording_replay::Replay::from_parsed(
        "2026-12-21/one".into(),
        "one".into(),
        "codex".into(),
        parsed,
    );
    app.recording_replay = Some(replay);
    assert_eq!(
        app.recording_replay.as_ref().map(|replay| replay.speed),
        Some(4)
    );
    assert_eq!(
        app.recording_replay
            .as_ref()
            .map(|replay| replay.markers.len()),
        Some(1)
    );

    let _ = update(&mut app, Msg::ReplaySeek(500.0));
    let _ = update(&mut app, Msg::ReplaySeek(1_010.0));
    assert_eq!(app.recording_seek_request, 2);
    assert_eq!(
        app.recording_seek_target
            .as_ref()
            .map(|target| target.request()),
        Some(2),
        "the active worker receives the newest seek target"
    );
    assert!(!app.recording_replay.as_ref().is_some_and(|replay| replay
        .snapshot()
        .lines
        .iter()
        .any(|line| line.contains("last"))));
    let mut sought = app
        .recording_replay
        .as_ref()
        .expect("replay remains open")
        .worker_copy();
    sought.seek_to(500.0);
    let _ = update(
        &mut app,
        Msg::ReplaySeeked(0, 1, Ok(std::sync::Arc::new(sought))),
    );
    assert!(!app.recording_replay.as_ref().is_some_and(|replay| replay
        .snapshot()
        .lines
        .iter()
        .any(|line| line.contains("last"))));
    let mut sought = app
        .recording_replay
        .as_ref()
        .expect("replay remains open")
        .worker_copy();
    sought.seek_to(1_010.0);
    let _ = update(
        &mut app,
        Msg::ReplaySeeked(0, 2, Ok(std::sync::Arc::new(sought))),
    );
    assert!(app.recording_replay.as_ref().is_some_and(|replay| replay
        .snapshot()
        .lines
        .iter()
        .any(|line| line.contains("last"))));
    let _ = update(&mut app, Msg::ReplaySpeed(16));
    let _ = update(&mut app, Msg::ReplaySkipIdle(false));
    let mut uncompressed = app
        .recording_replay
        .as_ref()
        .expect("replay remains open")
        .worker_copy();
    uncompressed.set_skip_idle(false);
    uncompressed.seek_to(1_010.0);
    let _ = update(
        &mut app,
        Msg::ReplaySeeked(0, 3, Ok(std::sync::Arc::new(uncompressed))),
    );

    let replay = app.recording_replay.as_ref().expect("replay remains open");
    assert_eq!(replay.speed, 16);
    assert!(!replay.skip_idle);
    assert_eq!(replay.total_ms, 120_000.0);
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
fn completed_title_result_updates_the_replay_and_list_view_model() {
    let mut app = window();
    app.panel.recordings.entries = Some(vec![entry("2026-12-21/one", false)]);
    recording_loaded(&mut app, "2026-12-21/one");
    let _ = update(
        &mut app,
        Msg::RecordingTitleSaved("2026-12-21/one".into(), 0, Ok("Release run".into())),
    );
    assert_eq!(
        app.recording_replay
            .as_ref()
            .map(|replay| replay.title.as_str()),
        Some("Release run")
    );
    assert_eq!(
        app.panel
            .recordings
            .entries
            .as_ref()
            .map(|entries| entries[0].title.as_str()),
        Some("Release run")
    );
}

#[test]
fn recording_stats_message_updates_the_window_state() {
    let mut app = window();
    app.panel.recordings.stats_loading = true;
    let _ = update(
        &mut app,
        Msg::RecordingStatsLoaded(
            0,
            Ok(dawsha_recordings::Stats {
                count: 2,
                bytes: 1536,
            }),
        ),
    );
    assert_eq!(
        app.panel.recordings.stats,
        Some(dawsha_recordings::Stats {
            count: 2,
            bytes: 1536
        })
    );
    assert!(!app.panel.recordings.stats_loading);
}

#[test]
fn an_old_recording_stats_result_cannot_replace_the_newer_request() {
    let mut app = window();
    app.recording_stats_request = 3;
    app.panel.recordings.stats_loading = true;
    let _ = update(
        &mut app,
        Msg::RecordingStatsLoaded(
            2,
            Ok(dawsha_recordings::Stats {
                count: 1,
                bytes: 10,
            }),
        ),
    );
    assert!(app.panel.recordings.stats_loading);
    assert!(app.panel.recordings.stats.is_none());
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
fn delete_all_is_disabled_when_there_are_no_finished_recordings() {
    let mut app = window();
    app.panel.recordings.entries = Some(vec![entry("2026-12-21/live", true)]);
    let _ = update(&mut app, Msg::AskDeleteAllRecordings);
    assert!(app.panel.recordings.confirm_all_count.is_none());
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
    let _ = update(&mut app, Msg::ConfirmDeleteAllRecordings);
    assert!(app.unsent.is_empty());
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
