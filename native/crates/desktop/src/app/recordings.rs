//! The Recordings tab and the Record sessions setting: listing the recordings, asking to delete one, and turning
//! recording on or off. A supervisor that may be an older build is never sent a recording message.

use super::prefs::change_settings;
use super::{App, Msg};
use crate::panel::RecordingDelete;
use crate::recordings::{link_records, set_recording_message, unavailable_note};
use dawsha_core::message::Message;
use iced::Task;
use std::fs;
use std::path::Path;

fn recording_supported(app: &App) -> bool {
    link_records(app.link.as_ref())
}

/// Turns recording on or off, when the connected supervisor understands it; otherwise the setting stays as it is.
pub(super) fn set_record_sessions(app: &mut App, enabled: bool) {
    if let Some(note) = unavailable_note(recording_supported(app)) {
        app.status = note.into();
        return;
    }
    change_settings(app, |s| s.record_sessions = enabled);
    app.send(set_recording_message(enabled));
}

/// At start, turns recording on again when the saved setting is on and the supervisor understands it.
pub(super) fn restore_recording(app: &mut App) {
    if app.settings.record_sessions && recording_supported(app) {
        app.send(set_recording_message(true));
    }
}

/// Asks the supervisor for the recordings again; the list arrives as a message.
pub(super) fn read_recordings(app: &mut App) -> Task<Msg> {
    app.send(Message::ListRecordings);
    recording_stats(app)
}

pub(super) fn recordings_show(app: &mut App) -> Task<Msg> {
    read_recordings(app)
}

/// Asks the user to confirm deleting one recording; nothing is deleted until they confirm.
pub(super) fn ask_delete_recording(app: &mut App, id: String, title: String) {
    app.panel.recordings.confirm = Some(RecordingDelete { id, title });
}

pub(super) fn cancel_delete_recording(app: &mut App) {
    app.panel.recordings.confirm = None;
}

/// Deletes the recording the user confirmed. Without a pending confirmation nothing is sent.
pub(super) fn confirm_delete_recording(app: &mut App) {
    let Some(delete) = app.panel.recordings.confirm.take() else {
        return;
    };
    app.send(Message::DeleteRecordings {
        ids: vec![delete.id],
    });
}

pub(super) fn read_recording(id: String, request: u64) -> Task<Msg> {
    let read_id = id.clone();
    Task::perform(
        async move {
            dawsha_recordings::RecordingStore::new(dawsha_recordings::paths::recordings_dir())
                .read(&read_id)
                .map_err(|error| error.to_string())
        },
        move |result| Msg::RecordingLoaded(id, request, result),
    )
}

pub(super) fn recording_loaded(app: &mut App, id: String, result: Result<String, String>) {
    match result {
        Ok(cast) => {
            let entry = app
                .panel
                .recordings
                .entries
                .as_ref()
                .and_then(|entries| entries.iter().find(|entry| entry.id == id));
            let (title, agent, live) = entry.map_or_else(
                || (id.clone(), String::from("shell"), false),
                |entry| (entry.title.clone(), entry.agent.clone(), entry.live),
            );
            match crate::recording_replay::Replay::parse(id, title.clone(), agent, &cast) {
                Ok(replay) => {
                    app.recording_title_draft = title;
                    app.recording_replay = Some(replay);
                    if live {
                        app.status = "This recording is still live; its title can be changed after it stops.".into();
                    }
                }
                Err(error) => app.status = error,
            }
        }
        Err(error) => app.status = error,
    }
}

pub(super) fn recording_stats(app: &mut App) -> Task<Msg> {
    app.panel.recordings.stats_loading = true;
    app.recording_stats_request = app.recording_stats_request.saturating_add(1);
    let request = app.recording_stats_request;
    Task::perform(
        async move {
            Ok(
                dawsha_recordings::RecordingStore::new(dawsha_recordings::paths::recordings_dir())
                    .stats(),
            )
        },
        move |result| Msg::RecordingStatsLoaded(request, result),
    )
}

pub(super) fn save_recording_title(id: String, request: u64, title: String) -> Task<Msg> {
    let save_id = id.clone();
    Task::perform(
        async move {
            write_recording_title(
                &dawsha_recordings::paths::recordings_dir(),
                &save_id,
                &title,
            )
        },
        move |result| Msg::RecordingTitleSaved(id, request, result),
    )
}

/// Saves a completed recording title inside the supplied recordings folder.
pub fn write_recording_title(root: &Path, id: &str, title: &str) -> Result<String, String> {
    if !dawsha_recordings::format::is_recording_id(id) {
        return Err("This recording path is invalid.".into());
    }
    let root = root
        .canonicalize()
        .map_err(|error| format!("Could not open the recordings folder: {error}"))?;
    let sidecar = root.join(format!("{id}.json"));
    let resolved = sidecar
        .canonicalize()
        .map_err(|error| format!("Could not find this recording: {error}"))?;
    if !resolved.starts_with(&root) {
        return Err("This recording is outside the recordings folder.".into());
    }
    let raw = fs::read_to_string(&resolved)
        .map_err(|error| format!("Could not read the recording details: {error}"))?;
    let mut meta = dawsha_recordings::format::RecordingMeta::from_json(&raw, id)
        .ok_or_else(|| "This recording has invalid details.".to_string())?;
    if meta.ended_at.is_none() {
        return Err("Stop this recording before changing its title.".into());
    }
    let title: String = title
        .chars()
        .take(dawsha_recordings::format::MAX_TITLE_CHARS)
        .collect();
    meta.title = title.clone();
    fs::write(&resolved, meta.to_json())
        .map_err(|error| format!("Could not save the recording title: {error}"))?;
    Ok(title)
}

pub(super) fn open_recordings_folder() -> Task<Msg> {
    Task::perform(
        async move {
            let path = dawsha_recordings::paths::recordings_dir();
            fs::create_dir_all(&path)
                .map_err(|error| format!("Could not create the recordings folder: {error}"))?;
            std::process::Command::new("explorer.exe")
                .arg(&path)
                .spawn()
                .map_err(|error| format!("Could not open the recordings folder: {error}"))?;
            Ok(())
        },
        Msg::Notified,
    )
}

pub(super) fn ask_delete_all(app: &mut App) {
    let count = app.panel.recordings.entries.as_ref().map_or(0, |entries| {
        entries.iter().filter(|entry| !entry.live).count()
    });
    app.panel.recordings.confirm_all_count = Some(count);
}

pub(super) fn cancel_delete_all(app: &mut App) {
    app.panel.recordings.confirm_all_count = None;
}

pub(super) fn confirm_delete_all(app: &mut App) {
    let Some(count) = app.panel.recordings.confirm_all_count.take() else {
        return;
    };
    if count == 0 {
        return;
    }
    let ids = app
        .panel
        .recordings
        .entries
        .as_ref()
        .into_iter()
        .flatten()
        .filter(|entry| !entry.live)
        .map(|entry| entry.id.clone())
        .collect::<Vec<_>>();
    if ids.len() != count {
        app.status = "The recording list changed. Refresh it and try again.".into();
        return;
    }
    app.panel.recordings.delete_all_pending = true;
    app.send(Message::DeleteRecordings { ids });
}

pub(super) fn delete_all_finished(app: &mut App, result: Result<usize, String>) {
    app.panel.recordings.delete_all_pending = false;
    match result {
        Ok(removed) => {
            app.status = format!("Deleted {removed} recordings.");
            app.send(Message::ListRecordings);
        }
        Err(error) => app.status = error,
    }
}
