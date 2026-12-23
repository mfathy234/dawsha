//! Start with Windows: reads and writes the app's Run entry and its approval, as Dawsha 1's login item APIs do.

use crate::desktop_settings::{login_item_args, DesktopSettings};
use crate::startup_registry::StartupRegistry;

/// Value name of the Run entry. Dawsha 1 defaults it to the AppUserModelId the app sets at start.
pub const LOGIN_ITEM_NAME: &str = "io.github.mfathy234.dawsha";

/// Login item state reported to the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginItemState {
    pub platform: String,
    pub packaged: bool,
    pub enabled: bool,
}

/// Start-with-Windows is only changed for an installed Windows build. Development runs and other platforms never touch the registry.
pub fn login_item_supported(platform: &str, packaged: bool) -> bool {
    packaged && platform == "win32"
}

/// Whether Windows will start this executable at sign-in, whatever its arguments.
pub fn read_login_item(
    registry: &dyn StartupRegistry,
    platform: &str,
    packaged: bool,
    executable: &str,
) -> Result<LoginItemState, String> {
    let enabled =
        login_item_supported(platform, packaged) && launches_at_login(registry, executable)?;
    Ok(LoginItemState {
        platform: platform.to_owned(),
        packaged,
        enabled,
    })
}

fn launches_at_login(registry: &dyn StartupRegistry, executable: &str) -> Result<bool, String> {
    let Some(command) = registry.run_command(LOGIN_ITEM_NAME)? else {
        return Ok(false);
    };
    if !command_runs(&command, executable) {
        return Ok(false);
    }
    Ok(approval_allows(
        registry.approval(LOGIN_ITEM_NAME)?.as_deref(),
    ))
}

/// Whether the Run command starts `executable`. Arguments are ignored; the program path must match case-insensitively.
fn command_runs(command: &str, executable: &str) -> bool {
    let trimmed = command.trim_start();
    let program = match trimmed.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default(),
        None => trimmed.split_whitespace().next().unwrap_or_default(),
    };
    !program.is_empty() && program.eq_ignore_ascii_case(executable)
}

/// Task Manager stores an odd first byte when it has turned the entry off. No record at all means it is on.
fn approval_allows(bytes: Option<&[u8]>) -> bool {
    bytes
        .and_then(|b| b.first())
        .is_none_or(|first| first % 2 == 0)
}

/// Enables or disables start-with-Windows, then reports what Windows actually does.
/// The command is `"<executable>"` plus the hidden-startup arguments.
pub fn set_login_item(
    registry: &dyn StartupRegistry,
    platform: &str,
    packaged: bool,
    executable: &str,
    enabled: bool,
    desktop: &DesktopSettings,
) -> Result<LoginItemState, String> {
    if !login_item_supported(platform, packaged) {
        return read_login_item(registry, platform, packaged, executable);
    }
    let command = enabled.then(|| startup_command(executable, &login_item_args(platform, desktop)));
    registry.set_run_command(LOGIN_ITEM_NAME, command.as_deref())?;
    registry.set_approval(LOGIN_ITEM_NAME, &approval_bytes(enabled))?;
    read_login_item(registry, platform, packaged, executable)
}

/// Keeps the Run entry in step when the hidden-startup arguments change, but never turns on an entry Windows has disabled.
pub fn reconcile_login_item(
    registry: &dyn StartupRegistry,
    platform: &str,
    packaged: bool,
    executable: &str,
    before: &DesktopSettings,
    after: &DesktopSettings,
) -> Result<(), String> {
    if !login_item_supported(platform, packaged)
        || login_item_args(platform, before) == login_item_args(platform, after)
    {
        return Ok(());
    }
    if read_login_item(registry, platform, packaged, executable)?.enabled {
        set_login_item(registry, platform, packaged, executable, true, after)?;
    }
    Ok(())
}

/// The command line Windows runs at sign-in: the quoted executable, then its arguments separated by spaces.
pub fn startup_command(executable: &str, args: &[String]) -> String {
    let quoted = format!("\"{executable}\"");
    if args.is_empty() {
        quoted
    } else {
        format!("{quoted} {}", args.join(" "))
    }
}

/// The 12-byte StartupApproved value: 0x02 for on, 0x03 for off. The time bytes are left zero.
fn approval_bytes(enabled: bool) -> [u8; 12] {
    if enabled {
        [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    } else {
        [3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    }
}
