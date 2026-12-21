use dawsha_desktop::app::{update, App, Msg};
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
fn blank_setup_commands_are_dropped_and_too_long_ones_warn() {
    let long = "x".repeat(SETUP_COMMAND_MAX + 1);
    let text = format!(
        r#"{{"worktreeSetup":{{"C:\\a":"  ","C:\\b":"dotnet restore","C:\\c":"{long}"}}}}"#
    );
    let (parsed, warnings) = parse(&text);
    assert_eq!(parsed.worktree_setup.len(), 1);
    assert_eq!(
        parsed.worktree_setup.get("C:\\b").map(String::as_str),
        Some("dotnet restore")
    );
    assert_eq!(warnings.len(), 1);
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
fn a_setup_key_of_the_wrong_shape_is_a_warning() {
    let (parsed, warnings) = parse(r#"{"worktreeSetup":"npm ci","pullRequests":[]}"#);
    assert!(parsed.worktree_setup.is_empty());
    assert_eq!(warnings.len(), 2);
}

#[test]
fn saving_a_setup_command_trims_it_and_clearing_it_removes_the_folder_entry() {
    let mut settings = Settings::default();
    save_setup_command(&mut settings, "C:\\work\\app", "  npm ci\n  npm build  ")
        .expect("the command is within the editor limit");
    assert_eq!(
        settings.worktree_setup["C:\\work\\app"],
        "npm ci\n  npm build"
    );

    save_setup_command(&mut settings, "C:\\work\\app", "  ").expect("a blank command skips setup");
    assert!(!settings.worktree_setup.contains_key("C:\\work\\app"));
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

#[test]
fn the_settings_save_action_keeps_the_command_under_its_windows_folder() {
    let folder = "C:\\work\\arabic-app";
    let mut settings = Settings {
        folder: Some(folder.into()),
        ..Settings::default()
    };
    settings
        .worktree_setup
        .insert(folder.into(), "old command".into());
    let mut app = App::new(None, String::new(), settings);
    app.settings_file = None;
    app.setup_command_editor = iced::widget::text_editor::Content::with_text("npm ci\necho مرحبا");

    let _ = update(&mut app, Msg::SaveSetupCommand);

    assert_eq!(app.settings.worktree_setup[folder], "npm ci\necho مرحبا");
}
