//! Start with Windows, ported from the Electron login item tests. Writes go to a fake registry; one test only reads the real Run key.
mod common;

use common::FakeRegistry;
use dawsha_system::{
    read_login_item, reconcile_login_item, set_login_item, startup_command, CloseBehavior,
    DesktopSettings, LOGIN_ITEM_NAME,
};

const EXE: &str = r"C:\Users\me\AppData\Local\Programs\Dawsha\Dawsha.exe";
const ON: u8 = 2;
const OFF: u8 = 3;

fn tray_hidden() -> DesktopSettings {
    DesktopSettings {
        close_behavior: CloseBehavior::Tray,
        start_hidden: true,
    }
}

fn quit_hidden() -> DesktopSettings {
    DesktopSettings {
        close_behavior: CloseBehavior::Quit,
        start_hidden: true,
    }
}

fn approval(first: u8) -> Vec<u8> {
    vec![first, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
}

#[test]
fn reads_windows_startup_approval_rather_than_a_saved_preference_or_matching_arguments() {
    let registry = FakeRegistry::with_run(LOGIN_ITEM_NAME, &format!("\"{EXE}\""));
    registry.set_raw_approval(LOGIN_ITEM_NAME, &approval(OFF));
    assert!(
        !read_login_item(&registry, "win32", true, EXE)
            .expect("read")
            .enabled
    );
    registry.set_raw_approval(LOGIN_ITEM_NAME, &approval(ON));
    assert!(
        read_login_item(&registry, "win32", true, EXE)
            .expect("read")
            .enabled
    );
    assert!(
        !read_login_item(&registry, "win32", true, r"C:\Other\Dawsha.exe")
            .expect("read")
            .enabled
    );
}

#[test]
fn an_entry_without_any_approval_record_counts_as_on_and_a_missing_entry_as_off() {
    let registry = FakeRegistry::with_run(LOGIN_ITEM_NAME, &format!("\"{EXE}\" --hidden"));
    assert!(
        read_login_item(&registry, "win32", true, EXE)
            .expect("read")
            .enabled
    );
    let empty = FakeRegistry::default();
    empty.set_raw_approval(LOGIN_ITEM_NAME, &approval(ON));
    assert!(
        !read_login_item(&empty, "win32", true, EXE)
            .expect("read")
            .enabled
    );
}

#[test]
fn matches_the_executable_path_case_insensitively_and_ignores_its_arguments() {
    let registry = FakeRegistry::with_run(
        LOGIN_ITEM_NAME,
        &format!("\"{}\" --hidden", EXE.to_uppercase()),
    );
    assert!(
        read_login_item(&registry, "win32", true, EXE)
            .expect("read")
            .enabled
    );
    let unquoted = FakeRegistry::with_run(LOGIN_ITEM_NAME, &format!("{EXE} --hidden"));
    assert!(
        read_login_item(&unquoted, "win32", true, EXE)
            .expect("read")
            .enabled
    );
}

#[test]
fn sets_the_executable_and_hidden_arguments_then_reads_the_actual_os_result() {
    let registry = FakeRegistry::default();
    let state = set_login_item(&registry, "win32", true, EXE, true, &tray_hidden()).expect("set");
    assert!(state.enabled);
    assert_eq!(state.platform, "win32");
    assert!(state.packaged);
    assert_eq!(
        registry
            .run_entries()
            .get(LOGIN_ITEM_NAME)
            .map(String::as_str),
        Some(format!("\"{EXE}\" --hidden").as_str())
    );
    assert_eq!(
        registry.approval_entries().get(LOGIN_ITEM_NAME),
        Some(&approval(ON))
    );
}

#[test]
fn reports_off_when_windows_keeps_the_entry_disabled_after_the_write() {
    let mut registry = FakeRegistry::default();
    registry.set_raw_approval(LOGIN_ITEM_NAME, &approval(OFF));
    registry.ignore_approval_writes = true;
    let state = set_login_item(&registry, "win32", true, EXE, true, &tray_hidden()).expect("set");
    assert!(!state.enabled);
}

#[test]
fn disabling_removes_the_run_entry() {
    let registry = FakeRegistry::with_run(LOGIN_ITEM_NAME, &format!("\"{EXE}\""));
    let state = set_login_item(&registry, "win32", true, EXE, false, &tray_hidden()).expect("set");
    assert!(!state.enabled);
    assert!(registry.run_entries().is_empty());
}

#[test]
fn removes_hidden_arguments_when_close_behavior_changes_without_enabling_a_disabled_os_entry() {
    let registry = FakeRegistry::with_run(LOGIN_ITEM_NAME, &format!("\"{EXE}\" --hidden"));
    registry.set_raw_approval(LOGIN_ITEM_NAME, &approval(ON));
    reconcile_login_item(
        &registry,
        "win32",
        true,
        EXE,
        &tray_hidden(),
        &quit_hidden(),
    )
    .expect("reconcile");
    assert_eq!(
        registry
            .run_entries()
            .get(LOGIN_ITEM_NAME)
            .map(String::as_str),
        Some(format!("\"{EXE}\"").as_str())
    );
    assert_eq!(
        registry.approval_entries().get(LOGIN_ITEM_NAME),
        Some(&approval(ON))
    );

    let disabled = FakeRegistry::with_run(LOGIN_ITEM_NAME, &format!("\"{EXE}\" --hidden"));
    disabled.set_raw_approval(LOGIN_ITEM_NAME, &approval(OFF));
    reconcile_login_item(
        &disabled,
        "win32",
        true,
        EXE,
        &tray_hidden(),
        &quit_hidden(),
    )
    .expect("reconcile");
    assert_eq!(
        disabled
            .run_entries()
            .get(LOGIN_ITEM_NAME)
            .map(String::as_str),
        Some(format!("\"{EXE}\" --hidden").as_str())
    );
}

#[test]
fn leaves_the_registry_alone_when_the_arguments_do_not_change() {
    let registry = FakeRegistry::with_run(LOGIN_ITEM_NAME, &format!("\"{EXE}\" --hidden"));
    registry.set_raw_approval(LOGIN_ITEM_NAME, &approval(ON));
    reconcile_login_item(
        &registry,
        "win32",
        true,
        EXE,
        &tray_hidden(),
        &tray_hidden(),
    )
    .expect("reconcile");
    assert_eq!(
        registry.approval_entries().get(LOGIN_ITEM_NAME),
        Some(&approval(ON))
    );
}

#[test]
fn never_changes_login_registration_in_development_or_on_linux() {
    let registry = FakeRegistry::default();
    let dev = set_login_item(&registry, "win32", false, EXE, true, &tray_hidden()).expect("set");
    assert!(!dev.packaged);
    assert!(!dev.enabled);
    let linux = set_login_item(&registry, "linux", true, EXE, true, &tray_hidden()).expect("set");
    assert!(!linux.enabled);
    assert!(registry.run_entries().is_empty());
    assert!(registry.approval_entries().is_empty());
    reconcile_login_item(
        &registry,
        "linux",
        true,
        EXE,
        &tray_hidden(),
        &quit_hidden(),
    )
    .expect("reconcile");
    assert!(registry.run_entries().is_empty());
}

#[test]
fn startup_command_quotes_the_executable_and_appends_arguments() {
    assert_eq!(startup_command(EXE, &[]), format!("\"{EXE}\""));
    assert_eq!(
        startup_command(EXE, &["--hidden".into()]),
        format!("\"{EXE}\" --hidden")
    );
}

#[cfg(windows)]
#[test]
fn reads_the_real_run_key_without_writing_to_it() {
    let state = read_login_item(
        &dawsha_system::WindowsRegistry,
        "win32",
        true,
        r"C:\dawsha-test\does-not-exist\Dawsha.exe",
    )
    .expect("read the real Run key");
    assert!(!state.enabled);
}
