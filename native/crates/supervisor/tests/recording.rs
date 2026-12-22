//! Session recording through a real supervisor: sessions are written as cast files that the recordings crate
//! reads, nothing is written while recording is off, and a window can list and delete recordings.
mod common;
use common::{spawn, Client, Supervisor};
use dawsha_core::message::Message;
use dawsha_core::recording::RecordingEntry;
use dawsha_recordings::RecordingStore;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn temp_folder(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("dawsha-rec-{tag}-{}-{nanos}", std::process::id()))
}

fn wait_for(
    client: &mut Client,
    secs: u64,
    mut done: impl FnMut(&Message) -> bool,
) -> Option<Message> {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if let Ok(m) = client.inbox.recv_timeout(Duration::from_millis(50)) {
            if done(&m) {
                return Some(m);
            }
        }
    }
    None
}

fn set_recording(client: &mut Client, enabled: bool, folder: &Path) {
    client
        .writer
        .send(&Message::SetRecording {
            enabled,
            folder: folder.to_string_lossy().into_owned(),
        })
        .expect("send set recording");
}

fn list(client: &mut Client) -> Vec<RecordingEntry> {
    client
        .writer
        .send(&Message::ListRecordings)
        .expect("send list");
    match wait_for(client, 10, |m| matches!(m, Message::Recordings { .. })) {
        Some(Message::Recordings { entries }) => entries,
        _ => panic!("the supervisor did not list recordings"),
    }
}

#[test]
fn a_recorded_session_is_a_cast_file_the_recordings_crate_reads() {
    let root = temp_folder("on");
    let sup = Supervisor::start();
    let mut client = sup.connect();
    set_recording(&mut client, true, &root);
    spawn(&mut client, &["cmd.exe", "/c", "echo recorded-line"]);
    assert!(
        wait_for(&mut client, 30, |m| matches!(m, Message::Exit { .. })).is_some(),
        "session ended"
    );

    let store = RecordingStore::new(root.clone());
    let stored = store.scan();
    assert_eq!(stored.len(), 1, "one recording on disk");
    let meta = &stored[0].meta;
    assert_eq!(meta.agent, "shell");
    assert_eq!(meta.exit_code, Some(0));
    assert!(meta.ended_at.is_some(), "the sidecar records the end");
    assert_eq!((meta.cols, meta.rows), (100, 30));
    let cast = store.read(&meta.id).expect("the cast reads back");
    assert!(cast
        .lines()
        .next()
        .is_some_and(|h| h.contains("\"version\"")));
    assert!(
        cast.contains("recorded-line"),
        "output was recorded: {cast}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_recording_off_no_file_is_created() {
    let root = temp_folder("off");
    let sup = Supervisor::start();
    let mut client = sup.connect();
    set_recording(&mut client, false, &root);
    spawn(&mut client, &["cmd.exe", "/c", "echo off-line"]);
    assert!(
        wait_for(&mut client, 30, |m| matches!(m, Message::Exit { .. })).is_some(),
        "session ended"
    );
    assert!(!root.exists(), "nothing is written while recording is off");
    assert!(list(&mut client).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn turning_recording_off_mid_session_closes_the_file() {
    let root = temp_folder("mid");
    let sup = Supervisor::start();
    let mut client = sup.connect();
    set_recording(&mut client, true, &root);
    spawn(&mut client, &["cmd.exe", "/q", "/k"]);
    assert!(
        wait_for(&mut client, 30, |m| matches!(m, Message::Snapshot(_))).is_some(),
        "session started"
    );
    let live = list(&mut client);
    assert_eq!(live.len(), 1);
    assert!(live[0].live && live[0].ended_at.is_none());

    set_recording(&mut client, false, &root);
    let closed = list(&mut client);
    assert_eq!(closed.len(), 1);
    assert!(!closed[0].live, "no longer being written");
    assert!(closed[0].ended_at.is_some(), "the sidecar has an end time");

    client
        .writer
        .send(&Message::DeleteRecordings {
            ids: vec![closed[0].id.clone()],
        })
        .expect("send delete");
    assert_eq!(
        wait_for(&mut client, 10, |m| matches!(m, Message::Deleted { .. })),
        Some(Message::Deleted { removed: 1 })
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_live_recording_can_be_paused_and_renamed_by_session_id() {
    let root = temp_folder("controls");
    let sup = Supervisor::start();
    let mut client = sup.connect();
    set_recording(&mut client, true, &root);
    spawn(&mut client, &["cmd.exe", "/q", "/k"]);
    let started = wait_for(&mut client, 10, |message| {
        matches!(message, Message::Started { .. })
    });
    let Some(Message::Started { session, .. }) = started else {
        panic!("the supervisor did not start the session");
    };
    client
        .writer
        .send(&Message::SetRecordingPaused {
            session,
            paused: true,
        })
        .expect("send pause request");
    assert_eq!(
        wait_for(&mut client, 10, |message| matches!(
            message,
            Message::RecordingPaused { .. }
        )),
        Some(Message::RecordingPaused {
            session,
            paused: Some(true)
        })
    );
    client
        .writer
        .send(&Message::SetRecordingTitle {
            session,
            title: "Renamed while live".into(),
        })
        .expect("send title request");
    assert_eq!(
        wait_for(&mut client, 10, |message| matches!(
            message,
            Message::RecordingTitleResult { .. }
        )),
        Some(Message::RecordingTitleResult {
            session,
            title: "Renamed while live".into(),
            error: None
        })
    );
    let listed = list(&mut client);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].title, "Renamed while live");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn delete_only_removes_recordings_inside_the_folder() {
    let root = temp_folder("del");
    let sentinel = root
        .parent()
        .expect("temp folder has a parent")
        .join(format!("dawsha-rec-sentinel-{}.txt", std::process::id()));
    let sup = Supervisor::start();
    let mut client = sup.connect();
    set_recording(&mut client, true, &root);
    spawn(&mut client, &["cmd.exe", "/c", "echo deletable"]);
    assert!(
        wait_for(&mut client, 30, |m| matches!(m, Message::Exit { .. })).is_some(),
        "session ended"
    );
    let id = list(&mut client)[0].id.clone();
    std::fs::create_dir_all(&root).expect("folder");
    std::fs::write(&sentinel, "keep").expect("sentinel");
    let escape = format!(
        "2026-01-01/../../{}",
        sentinel.file_name().unwrap_or_default().to_string_lossy()
    );

    client
        .writer
        .send(&Message::DeleteRecordings {
            ids: vec![escape, id],
        })
        .expect("send delete");
    assert_eq!(
        wait_for(&mut client, 10, |m| matches!(m, Message::Deleted { .. })),
        Some(Message::Deleted { removed: 1 }),
        "only the recording inside the folder is removed"
    );
    assert!(sentinel.exists(), "a file outside the folder is untouched");
    assert!(list(&mut client).is_empty());
    let _ = std::fs::remove_file(&sentinel);
    let _ = std::fs::remove_dir_all(&root);
}
