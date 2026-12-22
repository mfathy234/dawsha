//! Session recording as the window asks for it: whether the connected supervisor understands the recording messages,
//! and the message that turns recording on or off.

use dawsha_core::message::Message;

/// Shown in place of the Record sessions choices when the connected supervisor is an older build.
pub const RESTART_NOTE: &str = "Restart the background service to use recordings.";

/// Whether the connected supervisor is known to understand recording messages. The handshake only compares a
/// protocol number, which older builds share, so a supervisor this window did not start is not trusted.
pub fn supervisor_records(started_by_window: bool) -> bool {
    started_by_window
}

/// The note to show instead of the choices, or None when recording can be changed.
pub fn unavailable_note(supported: bool) -> Option<&'static str> {
    (!supported).then_some(RESTART_NOTE)
}

/// Turns recording on or off for sessions started from now on. An empty folder means the Electron recordings folder.
pub fn set_recording_message(enabled: bool) -> Message {
    Message::SetRecording {
        enabled,
        folder: String::new(),
    }
}

/// Whether the window's connected supervisor understands recording messages.
pub fn link_records(link: Option<&crate::link::Link>) -> bool {
    link.is_some_and(|link| supervisor_records(link.started_by_window))
}

/// A recording's size for the list: bytes, KB or MB.
pub fn size_text(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    if bytes < KB {
        format!("{bytes} B")
    } else if bytes < MB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    }
}

/// Finds the live session key appended to a recording id.
pub fn session_id(id: &str) -> Option<dawsha_core::ids::SessionId> {
    let suffix = id.rsplit('/').next()?;
    suffix.parse::<u64>().ok().map(dawsha_core::ids::SessionId)
}
