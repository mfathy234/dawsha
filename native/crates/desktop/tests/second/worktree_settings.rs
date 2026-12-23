use dawsha_desktop::settings::save_setup_command;
use dawsha_desktop::settings::{parse, to_json, Settings, SETUP_COMMAND_MAX};

#[test]
fn the_setup_commands_and_merge_confirmations_round_trip() {
    let mut settings = Settings::default();
    settings
        .worktree_setup
        .insert("C:\\work\\app".into(), "npm ci".into());
    settings.merge_confirmed.insert("C:\\work\\app".into());
    let (parsed, warnings) = parse(&to_json(&settings));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(parsed.worktree_setup, settings.worktree_setup);
    assert_eq!(parsed.merge_confirmed, settings.merge_confirmed);
}

#[test]
fn only_a_true_merge_confirmation_is_kept() {
    let (parsed, warnings) = parse(
        r#"{"pullRequests":{"C:\\a":{"mergeConfirmed":true},"C:\\b":{"mergeConfirmed":false},"C:\\c":{"tidyUp":true}}}"#,
    );
    assert!(warnings.is_empty());
    assert_eq!(parsed.merge_confirmed.len(), 1);
    assert!(parsed.merge_confirmed.contains("C:\\a"));
}

#[test]
fn saving_an_overlong_setup_command_is_rejected_without_changing_the_saved_value() {
    let mut settings = Settings::default();
    settings
        .worktree_setup
        .insert("C:\\work\\app".into(), "npm ci".into());
    let error = save_setup_command(
        &mut settings,
        "C:\\work\\app",
        &"x".repeat(SETUP_COMMAND_MAX + 1),
    )
    .expect_err("the editor has an 8,000 character limit");
    assert_eq!(error, "Setup command must be 8,000 characters or fewer.");
    assert_eq!(settings.worktree_setup["C:\\work\\app"], "npm ci");
}
