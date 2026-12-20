//! The Recordings tab and the Record sessions setting: listing the recordings, asking to delete one, and turning
//! recording on or off. A supervisor that may be an older build is never sent a recording message.

use super::prefs::change_settings;
use super::{App, Msg};
use crate::panel::RecordingDelete;
use crate::recordings::{link_records, set_recording_message, unavailable_note};
use dawsha_core::message::Message;
use iced::Task;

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
    Task::none()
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
