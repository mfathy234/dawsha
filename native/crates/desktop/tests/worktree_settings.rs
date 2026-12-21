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
