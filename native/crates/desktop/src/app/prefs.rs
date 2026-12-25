//! Settings: changing them, and reading and writing the settings file in the native data folder.

use super::App;
use crate::settings::{self, Settings};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const FILE_TRIES: u32 = 5;
/// Reading waits longer: starting without the settings is worse than starting a second later.
const READ_TRIES: u32 = 50;
const FILE_WAIT: Duration = Duration::from_millis(20);
const LOCKED: &str = "another program is holding it, so nothing you change now will be saved. Close Dawsha and start it again";

pub(super) fn change_settings(app: &mut App, change: impl FnOnce(&mut Settings)) {
    let mut next = app.settings.clone();
    change(&mut next);
    if next == app.settings {
        return;
    }
    let motion_changed = next.more.reduce_motion != app.settings.more.reduce_motion;
    let previous = std::mem::replace(&mut app.settings, next);
    crate::settings_more::share_agy_path(&app.settings.more.agy_path);
    super::agent_ui::sync_hub(app);
    if save_now(app) {
        app.settings_screen.error = None;
    } else if app.show_settings {
        app.settings = previous;
        super::agent_ui::sync_hub(app);
        app.settings_screen.error = Some(format!("The change was undone. {}", app.status));
    }
    if motion_changed {
        super::status::apply_motion(app);
    }
}

/// Writes the current settings to the settings file now, whether or not they changed.
pub(super) fn save_now(app: &mut App) -> bool {
    let Some(path) = app.settings_file.as_deref() else {
        return true;
    };
    match save_settings(path, &app.settings) {
        Ok(()) => true,
        Err(e) => {
            app.status = format!("Could not save settings: {e}");
            false
        }
    }
}

/// Where the settings file lives: `settings.json` in the native app's data folder.
pub fn settings_path() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join("settings.json")
}

/// Reads the settings file; a missing file gives the defaults, problems give warnings.
pub fn load_settings() -> (Settings, Vec<String>) {
    load_settings_from(&settings_path())
}

/// Reads the settings at `path`. A file that cannot be read is moved aside and named in the
/// warning, so the next save never writes the defaults over it.
pub fn load_settings_from(path: &Path) -> (Settings, Vec<String>) {
    let text = match with_retry(READ_TRIES, || std::fs::read_to_string(path)) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return (Settings::default(), vec![]),
        Err(_) => return (Settings::default(), vec![keep_aside(path)]),
    };
    if serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&text).is_err() {
        return (Settings::default(), vec![keep_aside(path)]);
    }
    settings::parse(&text)
}

fn keep_aside(path: &Path) -> String {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let backup = PathBuf::from(format!("{}.corrupt-{stamp}", path.display()));
    match with_retry(FILE_TRIES, || std::fs::rename(path, &backup)) {
        Ok(()) => format!(
            "it could not be read and was reset. The old file was kept as {}",
            backup.display()
        ),
        Err(_) => LOCKED.to_string(),
    }
}

/// Whether the settings are still in a file that could be neither read nor moved aside, so it must not be written.
pub fn settings_are_locked(warnings: &[String]) -> bool {
    warnings.iter().any(|warning| warning == LOCKED)
}

/// Another program (a virus scanner, a backup) can hold the file for a moment.
fn with_retry<T>(tries: u32, action: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    for _ in 1..tries {
        match action() {
            Err(e) if e.kind() != ErrorKind::NotFound => std::thread::sleep(FILE_WAIT),
            done => return done,
        }
    }
    action()
}

/// The order in which settings texts were made, and the newest one written to each file.
static MADE: AtomicU64 = AtomicU64::new(0);
static WRITTEN: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

/// Writes a temporary file and renames it, so a crash in between leaves the old settings whole.
pub(super) fn save_settings(path: &Path, settings: &Settings) -> std::io::Result<()> {
    write_ordered(path, &settings::to_json(settings), made())
}

/// Takes the settings as they are now and returns the write, for another thread. A later save is never written over.
pub(super) fn prepare_write(
    path: PathBuf,
    settings: &Settings,
) -> impl FnOnce() -> Result<(), String> + Send + 'static {
    let text = settings::to_json(settings);
    let number = made();
    move || write_ordered(&path, &text, number).map_err(|error| error.to_string())
}

fn made() -> u64 {
    MADE.fetch_add(1, Ordering::Relaxed) + 1
}

fn write_ordered(path: &Path, text: &str, number: u64) -> std::io::Result<()> {
    let mut written = WRITTEN.lock().unwrap_or_else(|held| held.into_inner());
    if written.get(path).is_some_and(|newest| *newest > number) {
        return Ok(());
    }
    with_retry(FILE_TRIES, || {
        dawsha_debug::store_file::write_atomic(path, text)
    })?;
    written.insert(path.to_path_buf(), number);
    Ok(())
}
