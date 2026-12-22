//! Agent version check messages update the isolated Settings window.

use dawsha_desktop::agent_versions::{
    check_using, check_with_runner, parse_version, resolve_executable, run_path, run_path_within,
    VersionRow,
};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use std::fs;
use std::time::Duration;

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

#[test]
fn a_failing_npm_is_asked_once_per_package_then_the_registry() {
    let mut npm_calls = 0;
    let rows = check_using(
        |name| Some(std::path::PathBuf::from(name)),
        |path, args| {
            if path.to_str() == Some("npm") && args.first() == Some(&"view") {
                npm_calls += 1;
            }
            None
        },
        |_| Some("9.9.9".into()),
    );
    assert_eq!(npm_calls, 2);
    assert_eq!(rows[0].latest.as_deref(), Some("9.9.9"));
    assert_eq!(rows[2].latest, None);
}

#[cfg(windows)]
fn spaced_folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("dawsha agent {name} {}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("create isolated test folder");
    folder
}

#[cfg(windows)]
#[test]
fn a_cmd_file_in_a_folder_with_a_space_prints_its_version() {
    let folder = spaced_folder("run");
    let tool = folder.join("tool.cmd");
    fs::write(&tool, "@echo off\r\necho tool 4.5.6 %1\r\n").expect("write harmless script");
    // npm also leaves a shell script without an extension beside the .cmd file.
    fs::write(folder.join("tool"), "#!/bin/sh\n").expect("write shell script");

    let out = run_path(&tool, &["--version"]);
    assert_eq!(out.as_deref().and_then(parse_version), Some("4.5.6".into()));
    let found = resolve_executable(folder.join("tool").to_str().expect("path"));
    assert_eq!(found, Some(tool));
    assert_eq!(run_path(&folder.join("a%PATH%.cmd"), &["--version"]), None);
    let _ = fs::remove_dir_all(folder);
}

#[cfg(windows)]
#[test]
fn a_call_that_takes_too_long_ends_everything_it_started() {
    let folder = spaced_folder("slow");
    let tool = folder.join("slow.cmd");
    fs::write(
        &tool,
        "@echo off\r\ncd /d \"%~dp0\"\r\npowershell -NoProfile -Command \"Start-Sleep -Seconds 5; Set-Content marker.txt late\"\r\n",
    )
    .expect("write harmless script");

    let out = run_path_within(&tool, &["--version"], Duration::from_secs(2));
    assert_eq!(out, None);
    std::thread::sleep(Duration::from_secs(7));
    assert!(
        !folder.join("marker.txt").exists(),
        "a child outlived the call"
    );
    let _ = fs::remove_dir_all(folder);
}
