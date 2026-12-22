//! Settings: changing them, and reading and writing the settings file in the native data folder.

use super::App;
use crate::settings::{self, Settings};

pub(super) fn change_settings(app: &mut App, change: impl FnOnce(&mut Settings)) {
    let mut next = app.settings.clone();
    change(&mut next);
    if next == app.settings {
        return;
    }
    app.settings = next;
    let Some(path) = app.settings_file.as_deref() else {
        return;
    };
    if let Err(e) = save_settings(path, &app.settings) {
        app.status = format!("Could not save settings: {e}");
    }
}

/// Where the settings file lives: `settings.json` in the native app's data folder.
pub fn settings_path() -> std::path::PathBuf {
    dawsha_supervisor::paths::data_dir().join("settings.json")
}

/// Reads the settings file; a missing file gives the defaults, problems give warnings.
pub fn load_settings() -> (Settings, Vec<String>) {
    match std::fs::read_to_string(settings_path()) {
        Ok(text) => settings::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Settings::default(), vec![]),
        Err(e) => (
            Settings::default(),
            vec![format!("Could not read settings: {e}")],
        ),
    }
}

fn save_settings(path: &std::path::Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Written aside and moved into place, so a reader never sees half a file.
    let aside = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&aside, settings::to_json(settings))?;
    std::fs::rename(&aside, path).inspect_err(|_| {
        // The write already failed; a leftover temporary file changes nothing.
        let _ = std::fs::remove_file(&aside);
    })
}
