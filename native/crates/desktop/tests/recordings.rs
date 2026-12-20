use dawsha_core::message::Message;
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
