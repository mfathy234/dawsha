//! What the system calls its own parts, where Windows and macOS use other words.

/// The Windows words, or the macOS ones on a Mac.
pub const fn on(windows: &'static str, mac: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        windows
    }
}
