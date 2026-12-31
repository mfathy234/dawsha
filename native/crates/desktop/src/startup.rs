//! Start with Windows, or open at login on macOS, for the native preview. On Windows: its own Run entry and Task Manager approval, so Dawsha 1's
//! startup entry is never changed. The logic follows `dawsha_system`'s login item, which is fixed to the Dawsha 1 name.

use dawsha_system::{startup_command, StartupRegistry};
use std::path::Path;

/// Value name of the native preview's Run entry.
pub const RUN_VALUE_NAME: &str = "io.github.mfathy234.dawsha.native";

/// Whether the native preview can change start-with-Windows: only an installed build can, not a development run.
pub fn is_supported(windows: bool, executable: &Path) -> bool {
    windows
        && !executable
            .components()
            .any(|part| part.as_os_str() == "target")
}

/// What the window shows for start-with-Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartupState {
    pub supported: bool,
    pub enabled: bool,
}

/// `run` for a Mac: the login item lives in `agents`. Without an installed `app` nothing is read or written.
#[cfg(target_os = "macos")]
pub fn run_mac(
    agents: &Path,
    app: Option<&Path>,
    change: Option<bool>,
) -> Result<StartupState, String> {
    use dawsha_system::launch_agent;
    let Some(app) = app.and_then(Path::to_str) else {
        return Ok(StartupState {
            supported: false,
            enabled: false,
        });
    };
    let enabled = match change {
        Some(enabled) => launch_agent::write(agents, RUN_VALUE_NAME, app, enabled)?,
        None => launch_agent::read(agents, RUN_VALUE_NAME, app)?,
    };
    Ok(StartupState {
        supported: true,
        enabled,
    })
}

/// Reads, or changes when `change` is Some, the start-with-Windows state. Unsupported builds never touch the registry.
pub fn run(
    registry: &dyn StartupRegistry,
    executable: &str,
    supported: bool,
    change: Option<bool>,
) -> Result<StartupState, String> {
    if !supported {
        return Ok(StartupState {
            supported,
            enabled: false,
        });
    }
    let enabled = match change {
        Some(enabled) => write(registry, executable, enabled)?,
        None => read(registry, executable)?,
    };
    Ok(StartupState { supported, enabled })
}

/// Whether Windows starts `executable` at sign-in: the Run entry names it and Task Manager has not turned it off.
pub fn read(registry: &dyn StartupRegistry, executable: &str) -> Result<bool, String> {
    let Some(command) = registry.run_command(RUN_VALUE_NAME)? else {
        return Ok(false);
    };
    if !command_runs(&command, executable) {
        return Ok(false);
    }
    Ok(approved(registry.approval(RUN_VALUE_NAME)?.as_deref()))
}

/// Adds or removes the Run entry and sets its approval, then reports what Windows will do.
pub fn write(
    registry: &dyn StartupRegistry,
    executable: &str,
    enabled: bool,
) -> Result<bool, String> {
    write_hidden(registry, executable, enabled, false)
}

/// Adds or removes the native Run entry and optionally passes `--hidden` so the window starts in the tray.
pub fn write_hidden(
    registry: &dyn StartupRegistry,
    executable: &str,
    enabled: bool,
    hidden: bool,
) -> Result<bool, String> {
    let command = enabled.then(|| {
        let args = if hidden {
            vec!["--hidden".to_string()]
        } else {
            Vec::new()
        };
        startup_command(executable, &args)
    });
    registry.set_run_command(RUN_VALUE_NAME, command.as_deref())?;
    registry.set_approval(RUN_VALUE_NAME, &approval_bytes(enabled))?;
    read(registry, executable)
}

/// Whether the Run command starts `executable`. The program path must match case-insensitively; arguments are ignored.
fn command_runs(command: &str, executable: &str) -> bool {
    let trimmed = command.trim_start();
    let program = match trimmed.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default(),
        None => trimmed.split_whitespace().next().unwrap_or_default(),
    };
    !program.is_empty() && program.eq_ignore_ascii_case(executable)
}

/// Task Manager stores an odd first byte once it has turned the entry off. No record means it is on.
fn approved(bytes: Option<&[u8]>) -> bool {
    bytes
        .and_then(|b| b.first())
        .is_none_or(|first| first % 2 == 0)
}

/// The 12-byte StartupApproved value: 0x02 for on, 0x03 for off.
fn approval_bytes(enabled: bool) -> [u8; 12] {
    let mut bytes = [0u8; 12];
    bytes[0] = if enabled { 2 } else { 3 };
    bytes
}
