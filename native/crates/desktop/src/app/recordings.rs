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

/// Replaces the recording list and prepares rows matching the current search.
pub(super) fn set_entries(app: &mut App, entries: Vec<dawsha_core::recording::RecordingEntry>) {
    app.panel.recordings.filtered_entries = filter_entries(&entries, &app.panel.recordings.query);
    app.panel.recordings.entries = Some(entries);
}

/// Updates the recording search and its visible list on user input.
pub(super) fn search(app: &mut App, query: String) {
    app.panel.recordings.query = query;
    if let Some(entries) = &app.panel.recordings.entries {
        app.panel.recordings.filtered_entries =
            filter_entries(entries, &app.panel.recordings.query);
    }
}

/// Returns recordings whose title, project or agent matches the query, newest first.
pub fn filter_entries(
    entries: &[dawsha_core::recording::RecordingEntry],
    query: &str,
) -> Vec<dawsha_core::recording::RecordingEntry> {
    let needle = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|entry| {
            needle.is_empty()
                || entry.title.to_lowercase().contains(&needle)
                || entry.project_name.to_lowercase().contains(&needle)
                || entry.agent.to_lowercase().contains(&needle)
        })
        .cloned()
        .collect()
}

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

pub(super) fn read_recording(
    id: String,
    title: String,
    agent: String,
    duration_ms: f64,
    request: u64,
) -> Task<Msg> {
    let read_id = id.clone();
    Task::perform(
        async move {
            let cast =
                dawsha_recordings::RecordingStore::new(dawsha_recordings::paths::recordings_dir())
                    .read(&read_id)
                    .map_err(|error| error.to_string())?;
            let mut parsed = crate::recording_replay::Replay::parse(read_id, title, agent, &cast)?;
            parsed.extend_duration(duration_ms);
            Ok(parsed)
        },
        move |result| Msg::RecordingLoaded(id, request, result),
    )
}

pub(super) fn recording_loaded(
    app: &mut App,
    id: String,
    result: Result<crate::recording_replay::ParsedReplay, String>,
) {
    match result {
        Ok(replay) => {
            let entry = app
                .panel
                .recordings
                .entries
                .as_ref()
                .and_then(|entries| entries.iter().find(|entry| entry.id == id));
            let title = entry.map_or_else(|| id.clone(), |entry| entry.title.clone());
            let agent = entry.map_or_else(|| "shell".to_string(), |entry| entry.agent.clone());
            let live = entry.is_some_and(|entry| entry.live);
            app.recording_title_draft = title.clone();
            app.recording_replay = Some(crate::recording_replay::Replay::from_parsed(
                id, title, agent, replay,
            ));
            if live {
                app.status =
                    "This recording is live; title changes are sent to the supervisor.".into();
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
    dawsha_recordings::format::write_meta_atomic(&resolved, &meta.to_json())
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
    app.panel.recordings.confirm_all_count = (count > 0).then_some(count);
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
    app.panel.recordings.delete_all_expected = Some(count);
    app.panel.recordings.delete_all_deadline =
        Some(std::time::Instant::now() + std::time::Duration::from_secs(8));
    app.send(Message::DeleteRecordings { ids });
}

pub(super) fn delete_all_finished(app: &mut App, expected: usize, result: Result<usize, String>) {
    app.panel.recordings.delete_all_pending = false;
    app.panel.recordings.delete_all_expected = None;
    app.panel.recordings.delete_all_deadline = None;
    match result {
        Ok(removed) => {
            if removed == expected {
                let noun = if removed == 1 {
                    "recording"
                } else {
                    "recordings"
                };
                app.status = format!("Deleted {removed} {noun}.");
                app.send(Message::ListRecordings);
            } else if removed == 0 {
                let noun = if expected == 1 {
                    "recording"
                } else {
                    "recordings"
                };
                app.status = format!("Could not delete any of the {expected} {noun}.");
                app.send(Message::ListRecordings);
            } else {
                app.status = format!(
                    "Deleted {removed} of {expected} recordings; some could not be deleted."
                );
                app.send(Message::ListRecordings);
            }
        }
        Err(error) => app.status = error,
    }
}
