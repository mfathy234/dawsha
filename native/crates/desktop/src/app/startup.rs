//! Start with Windows, or open at login on macOS, in the Settings card: reading and changing the native preview's entry off the window's thread.

use super::{App, Msg};
use crate::startup::StartupState;
use iced::Task;

/// Reads the start-with-Windows state for the Settings card.
pub(super) fn startup_read() -> Task<Msg> {
    startup_task(None, None)
}

/// Turns start-with-Windows on or off, then reports what Windows will do.
pub(super) fn startup_set(enabled: bool, hidden: bool) -> Task<Msg> {
    startup_task(Some(enabled), Some(hidden))
}

/// Updates whether an enabled Run entry starts in the tray.
pub(super) fn startup_hidden_set(hidden: bool, enabled: bool) -> Task<Msg> {
    startup_task(Some(enabled), Some(hidden))
}

pub(super) fn startup_loaded(app: &mut App, result: Result<StartupState, String>) {
    match result {
        Ok(state) => app.startup = Some(state),
        Err(error) => app.status = error,
    }
}

#[cfg(windows)]
fn startup_task(change: Option<bool>, hidden: Option<bool>) -> Task<Msg> {
    use crate::startup::{is_supported, run, write_hidden};
    use dawsha_system::WindowsRegistry;
    let Ok(path) = std::env::current_exe() else {
        return Task::done(Msg::StartupLoaded(Err(
            "Windows startup settings could not be read.".into(),
        )));
    };
    // A portable copy never registers anything with Windows.
    let supported = is_supported(true, &path) && dawsha_core::portable::root().is_none();
    let executable = path.to_string_lossy().into_owned();
    crate::work::perform(
        async move {
            let state = run(&WindowsRegistry, &executable, supported, change)?;
            if let Some(hidden) = hidden.filter(|_| supported) {
                write_hidden(&WindowsRegistry, &executable, state.enabled, hidden)?;
                run(&WindowsRegistry, &executable, supported, None)
            } else {
                Ok(state)
            }
        },
        Msg::StartupLoaded,
    )
}

/// The window cannot start hidden on a Mac, which has no menu bar icon to open it from.
#[cfg(target_os = "macos")]
fn startup_task(change: Option<bool>, _hidden: Option<bool>) -> Task<Msg> {
    crate::work::perform(
        async move {
            let failed = || "The macOS login settings could not be read.".to_string();
            let home = std::env::var_os("HOME").ok_or_else(failed)?;
            let exe = std::env::current_exe().map_err(|_| failed())?;
            // A portable copy never registers anything with macOS.
            let app = crate::mac_install::installed_app(&exe)
                .filter(|_| dawsha_core::portable::root().is_none());
            let agents = std::path::Path::new(&home).join("Library/LaunchAgents");
            crate::startup::run_mac(&agents, app, change)
        },
        Msg::StartupLoaded,
    )
}

#[cfg(not(any(windows, target_os = "macos")))]
fn startup_task(_change: Option<bool>, _hidden: Option<bool>) -> Task<Msg> {
    Task::done(Msg::StartupLoaded(Ok(StartupState {
        supported: false,
        enabled: false,
    })))
}
