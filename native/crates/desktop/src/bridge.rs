//! Where the Claude Code status bridge lives. The native build uses the same files as the
//! Electron app (`%APPDATA%\Dawsha\bin` and `\status`), so one install serves both.

use dawsha_status::BridgeLocations;
use std::path::PathBuf;

/// Install or remove, as the user picked in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeAction {
    Install,
    Remove,
}

/// The Electron app's data folder: `DAWSHA_USER_DATA`, else `%APPDATA%\Dawsha`.
pub fn user_data_dir() -> Option<PathBuf> {
    std::env::var_os("DAWSHA_USER_DATA")
        .map(PathBuf::from)
        .or_else(dawsha_core::portable::shared_data_dir)
        .or_else(|| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Dawsha")))
}

/// Claude Code's settings file: `DAWSHA_CLAUDE_HOME\settings.json`, else `~\.claude\settings.json` (as Electron).
pub fn claude_settings_path() -> Option<PathBuf> {
    std::env::var_os("DAWSHA_CLAUDE_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|h| PathBuf::from(h).join(".claude"))
        })
        .map(|dir| dir.join("settings.json"))
}

/// `node.exe` on PATH (the hook script runs with Node), skipping empty Store placeholders.
pub fn find_node() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("node.exe"))
        .find(|candidate| crate::app::is_program(candidate))
}

/// The bridge's files for this user, or None when the folders cannot be worked out.
pub fn locations() -> Option<BridgeLocations> {
    let data = user_data_dir()?;
    Some(BridgeLocations {
        settings_path: claude_settings_path()?,
        bin_dir: data.join("bin"),
        status_dir: data.join("status"),
        node_path: find_node(),
    })
}
