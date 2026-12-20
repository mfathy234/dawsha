//! Desktop lifecycle preferences, ported from the Electron desktop settings tests.
use dawsha_system::{
    close_action, login_item_args, sanitize_desktop_settings, start_hidden, CloseAction,
    CloseBehavior, DesktopSettings,
};
use serde_json::json;

fn settings(close: CloseBehavior, hidden: bool) -> DesktopSettings {
    DesktopSettings {
        close_behavior: close,
        start_hidden: hidden,
    }
}

#[test]
fn keeps_quit_as_the_default_and_repairs_invalid_preferences() {
    assert_eq!(
        sanitize_desktop_settings(&json!(null)),
        settings(CloseBehavior::Quit, false)
    );
    assert_eq!(
        sanitize_desktop_settings(&json!({"closeBehavior": "exit", "startHidden": "yes"})),
        settings(CloseBehavior::Quit, false)
    );
    assert_eq!(
        sanitize_desktop_settings(&json!({"closeBehavior": "tray", "startHidden": true})),
        settings(CloseBehavior::Tray, true)
    );
}

#[test]
fn close_behaviour_depends_on_quitting_and_tray_availability() {
    let cases = [
        (CloseBehavior::Quit, false, true, CloseAction::Quit),
        (CloseBehavior::Tray, false, true, CloseAction::Hide),
        (CloseBehavior::Tray, true, true, CloseAction::Quit),
        (CloseBehavior::Quit, true, true, CloseAction::Quit),
        (CloseBehavior::Tray, false, false, CloseAction::Quit),
    ];
    for (setting, quitting, tray, expected) in cases {
        assert_eq!(
            close_action(setting, quitting, tray),
            expected,
            "{setting:?} {quitting} {tray}"
        );
    }
}

#[test]
fn only_registers_hidden_windows_startup_while_keep_running_is_enabled() {
    assert_eq!(
        login_item_args("win32", &settings(CloseBehavior::Tray, true)),
        vec!["--hidden"]
    );
    assert!(login_item_args("win32", &settings(CloseBehavior::Quit, true)).is_empty());
    assert!(login_item_args("win32", &settings(CloseBehavior::Tray, false)).is_empty());
    assert!(login_item_args("darwin", &settings(CloseBehavior::Tray, true)).is_empty());
}

#[test]
fn parses_the_exact_hidden_flag_never_filenames_or_similar_flags() {
    let tray = settings(CloseBehavior::Tray, true);
    let argv = |arg: &str| vec!["app.exe".to_string(), arg.to_string()];
    assert!(start_hidden(&argv("--hidden"), "win32", &tray, false));
    for arg in [r"C:\--hidden", "--hidden=true", "--not-hidden"] {
        assert!(!start_hidden(&argv(arg), "win32", &tray, false), "{arg}");
    }
    assert!(!start_hidden(
        &argv("--hidden"),
        "win32",
        &settings(CloseBehavior::Quit, true),
        false
    ));
    assert!(start_hidden(&[], "darwin", &tray, true));
    assert!(!start_hidden(
        &[],
        "darwin",
        &settings(CloseBehavior::Quit, true),
        true
    ));
    assert!(!start_hidden(&[], "darwin", &tray, false));
    assert!(!start_hidden(
        &[],
        "darwin",
        &settings(CloseBehavior::Tray, false),
        true
    ));
}
