//! What the system calls its own parts, where Windows and macOS use other words.

/// The computer Dawsha runs on, inside a sentence.
pub const THIS_PC: &str = on("this PC", "this Mac");

/// The Windows words, or the macOS ones on a Mac.
pub const fn on(windows: &'static str, mac: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        windows
    }
}
