//! The optional `dawsha-native` command: the installer puts it in `bin` beside the app, and Settings
//! puts that folder on the user's PATH. The released app keeps the name `dawsha`.

use std::path::PathBuf;

/// What the command is called.
pub const COMMAND: &str = "dawsha-native";
const UNAVAILABLE: &str = "The dawsha-native command comes with the installed app.";

/// The installed copy's `bin` folder; `None` for a portable or development copy, which has none.
fn folder() -> Option<PathBuf> {
    if dawsha_core::portable::root().is_some() {
        return None;
    }
    let bin = std::env::current_exe().ok()?.parent()?.join("bin");
    bin.join("dawsha-native.cmd").is_file().then_some(bin)
}

/// Whether the folder is on PATH; `None` where the command is not offered or PATH cannot be read.
pub fn read() -> Option<bool> {
    let folder = folder()?;
    #[cfg(windows)]
    {
        use dawsha_system::UserPath;
        let value = dawsha_system::WindowsUserPath.read().ok()?;
        Some(dawsha_system::path_has(&value, &folder.to_string_lossy()))
    }
    #[cfg(not(windows))]
    {
        let _ = folder;
        None
    }
}

/// Puts the folder on PATH or takes it off, only because the person asked.
pub fn set(on: bool) -> Result<bool, String> {
    let folder = folder().ok_or_else(|| UNAVAILABLE.to_string())?;
    #[cfg(windows)]
    {
        let state = dawsha_system::set_on_path(
            &dawsha_system::WindowsUserPath,
            &folder.to_string_lossy(),
            on,
        )?;
        // Off the window's thread: a program that does not answer holds the broadcast up.
        std::thread::spawn(dawsha_winsafe::broadcast_environment_change);
        Ok(state)
    }
    #[cfg(not(windows))]
    {
        let _ = (folder, on);
        Err(UNAVAILABLE.to_string())
    }
}
