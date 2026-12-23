//! Where the Electron app keeps its recordings: `%APPDATA%\Dawsha\recordings`, with the same env override.

use std::ffi::OsString;
use std::path::PathBuf;

/// The Electron user-data folder, given a way to read environment variables.
/// `DAWSHA_USER_DATA` wins, then `%APPDATA%\Dawsha`, then `%USERPROFILE%\AppData\Roaming\Dawsha`.
pub fn user_data_dir_with(get: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let non_empty = |name: &str| {
        get(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(dir) = non_empty("DAWSHA_USER_DATA") {
        return dir;
    }
    let roaming = non_empty("APPDATA")
        .or_else(|| {
            non_empty("USERPROFILE")
                .or_else(|| non_empty("HOME"))
                .map(|home| home.join("AppData").join("Roaming"))
        })
        .unwrap_or_else(std::env::temp_dir);
    roaming.join("Dawsha")
}

/// The Electron user-data folder from the real environment.
pub fn user_data_dir() -> PathBuf {
    user_data_dir_with(|name| {
        std::env::var_os(name).or_else(|| {
            (name == "DAWSHA_USER_DATA")
                .then(dawsha_core::portable::shared_data_dir)
                .flatten()
                .map(OsString::from)
        })
    })
}

/// The recordings folder inside a user-data folder.
pub fn recordings_dir_in(user_data: &std::path::Path) -> PathBuf {
    user_data.join("recordings")
}

/// The recordings folder the Electron app writes to.
pub fn recordings_dir() -> PathBuf {
    recordings_dir_in(&user_data_dir())
}
