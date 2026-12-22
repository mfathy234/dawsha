//! The clock as the system writes it: 24 hours, or 12 hours with AM and PM.

use std::sync::OnceLock;

static TWELVE_HOURS: OnceLock<bool> = OnceLock::new();

/// Reads the user's time format once. Call it off the window's thread.
pub fn read_system_format() {
    TWELVE_HOURS.get_or_init(|| {
        dawsha_system::time_format::short_time_format().is_some_and(|format| format.contains('h'))
    });
}

/// The `chrono` pattern of the clock; 24 hours until the system's format has been read.
pub fn pattern() -> &'static str {
    if TWELVE_HOURS.get().copied().unwrap_or(false) {
        "%I:%M %p"
    } else {
        "%H:%M"
    }
}
