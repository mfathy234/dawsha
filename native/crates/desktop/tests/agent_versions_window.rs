//! Agent version check messages update the isolated Settings window.

use dawsha_desktop::agent_versions::{check_with_runner, parse_version, VersionRow};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use std::fs;

#[test]
fn version_check_results_are_rendered_in_settings_and_parser_handles_text() {
    assert_eq!(parse_version("Claude Code 1.2.3"), Some("1.2.3".into()));
    assert_eq!(
        parse_version("codex v0.99.0-beta.1"),
        Some("0.99.0-beta.1".into())
    );
    assert_eq!(parse_version("إصدار غير معروف"), None);
    assert_eq!(parse_version(""), None);

    let fake_folder =
        std::env::temp_dir().join(format!("dawsha-agent-version-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&fake_folder);
    fs::create_dir_all(&fake_folder).expect("create isolated test folder");
    let mut app = App::new(None, String::new(), Settings::default());
    let _ = update(&mut app, Msg::CheckAgentVersions);
    assert!(app.agent_versions.checking);
    let _ = update(
        &mut app,
        Msg::AgentVersionsLoaded(vec![
            VersionRow {
                name: "Claude Code",
                installed: Some("1.2.3".into()),
                latest: Some("1.3.0".into()),
                update_available: true,
            },
            VersionRow {
                name: "Codex CLI",
                installed: None,
                latest: Some("0.99.0".into()),
                update_available: false,
            },
        ]),
    );
    assert!(!app.agent_versions.checking);
    assert_eq!(
        app.agent_versions.rows[0].installed.as_deref(),
        Some("1.2.3")
    );
    assert!(app.agent_versions.rows[0].update_available);
    let _window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    let _ = fs::remove_dir_all(fake_folder);
}

#[test]
fn version_lookup_uses_injected_runner_and_never_needs_network() {
    let rows = check_with_runner(
        |name| Some(std::path::PathBuf::from(name)),
        |path, args| match (path.to_str()?, args) {
            ("claude", ["--version"]) => Some("claude 1.2.3".into()),
            ("codex", ["--version"]) => Some("codex 0.9.0".into()),
            ("agy", ["--version"]) => Some("agy 2.0.0".into()),
            ("npm", ["view", "@anthropic-ai/claude-code", "version"]) => Some("1.3.0".into()),
            ("npm", ["view", "@openai/codex", "version"]) => Some("0.9.0".into()),
            _ => None,
        },
    );
    assert_eq!(rows[0].installed.as_deref(), Some("1.2.3"));
    assert!(rows[0].update_available);
    assert_eq!(rows[1].latest.as_deref(), Some("0.9.0"));
    assert_eq!(rows[2].installed.as_deref(), Some("2.0.0"));
}
