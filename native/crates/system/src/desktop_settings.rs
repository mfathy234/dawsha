//! Desktop lifecycle preferences: what the close button does, and whether a launch starts hidden.

use serde_json::Value;

/// What the window's close button does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloseBehavior {
    /// Closing the window quits the app. The default.
    #[default]
    Quit,
    /// Closing the window keeps the app running in the tray.
    Tray,
}

/// The saved desktop preferences.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DesktopSettings {
    pub close_behavior: CloseBehavior,
    pub start_hidden: bool,
}

/// What a close request does with the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAction {
    Hide,
    Quit,
}

/// Repairs saved preferences: anything unknown becomes the default.
pub fn sanitize_desktop_settings(value: &Value) -> DesktopSettings {
    DesktopSettings {
        close_behavior: match value.get("closeBehavior").and_then(Value::as_str) {
            Some("tray") => CloseBehavior::Tray,
            _ => CloseBehavior::Quit,
        },
        start_hidden: value.get("startHidden").and_then(Value::as_bool) == Some(true),
    }
}

/// A real Quit always wins over keeping the window in the tray, and without a tray the window can never be hidden.
pub fn close_action(
    preference: CloseBehavior,
    quitting: bool,
    tray_available: bool,
) -> CloseAction {
    if !quitting && tray_available && preference == CloseBehavior::Tray {
        CloseAction::Hide
    } else {
        CloseAction::Quit
    }
}

/// The arguments registered with the Windows start entry. Only Windows keeps the app hidden at login.
pub fn login_item_args(platform: &str, settings: &DesktopSettings) -> Vec<String> {
    if platform == "win32"
        && settings.close_behavior == CloseBehavior::Tray
        && settings.start_hidden
    {
        vec!["--hidden".into()]
    } else {
        Vec::new()
    }
}

/// Whether this launch starts hidden. Only the exact `--hidden` argument counts, and only while keep-running is on.
/// On macOS, a launch opened at login also counts.
pub fn start_hidden(
    argv: &[String],
    platform: &str,
    settings: &DesktopSettings,
    opened_at_login: bool,
) -> bool {
    if settings.close_behavior != CloseBehavior::Tray {
        return false;
    }
    argv.iter().any(|arg| arg == "--hidden")
        || (platform == "darwin" && opened_at_login && settings.start_hidden)
}
