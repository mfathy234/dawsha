//! Desktop lifecycle preferences, ported from the Dawsha 1 desktop settings tests.
use dawsha_system::{close_action, login_item_args, CloseAction, CloseBehavior, DesktopSettings};

fn settings(close: CloseBehavior, hidden: bool) -> DesktopSettings {
    DesktopSettings {
        close_behavior: close,
        start_hidden: hidden,
    }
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
