//! Run discovery: framework detection, package manager inheritance, conflicts, bounds and symlink safety (runDiscovery.test.ts).

use crate::common::TempTree;
use dawsha_services::run_commands::{sanitize_run_overrides, RunManager};
use dawsha_services::run_discovery::{discover_run_commands, DetectedRuns, DiscoveryOptions};
use serde_json::json;

fn discover(tree: &TempTree) -> DetectedRuns {
    discover_run_commands(tree.path(), &DiscoveryOptions::default()).expect("discovery")
}

fn joined(warnings: &[String]) -> String {
    warnings.join(" ")
}

#[test]
fn discovers_angular_serve_and_standalone_blazor_launch_profiles() {
    let tree = TempTree::with_files(
        "disc-frameworks",
        &[
            ("package.json", r#"{"scripts":{"serve":"ng serve --ssl"}}"#),
            (
                "Client/Client.csproj",
                r#"<Project Sdk="Microsoft.NET.Sdk.BlazorWebAssembly" />"#,
            ),
            (
                "Client/Properties/launchSettings.json",
                r#"{"profiles":{"https":{"commandName":"Project"}}}"#,
            ),
        ],
    );
    let result = discover(&tree);
    let serve = result.commands.iter().find(|c| {
        c.args
            .as_ref()
            .is_some_and(|a| a.iter().any(|x| x == "serve"))
    });
    assert_eq!(serve.and_then(|c| c.framework.as_deref()), Some("Angular"));
    let https = result.commands.iter().find(|c| {
        c.args
            .as_ref()
            .is_some_and(|a| a.iter().any(|x| x == "https"))
    });
    assert_eq!(https.and_then(|c| c.framework.as_deref()), Some("Blazor"));
}

#[test]
fn handles_commented_launch_profiles_without_copying_their_environment_secrets() {
    let tree = TempTree::with_files(
        "disc-comments",
        &[
            ("App.csproj", r#"<Project Sdk="Microsoft.NET.Sdk.Web"/>"#),
            (
                "Properties/launchSettings.json",
                r#"{ // comment
 "profiles": {"Dev": {"commandName":"Project", "environmentVariables":{"TOKEN":"secret-value"}},"IIS":{"commandName":"IISExpress"},},}"#,
            ),
        ],
    );
    let result = discover(&tree);
    assert!(result.commands.iter().any(|c| c
        .args
        .as_ref()
        .is_some_and(|a| a.iter().any(|x| x == "Dev"))));
    assert!(!format!("{:?}", result).contains("secret-value"));
    assert!(joined(&result.warnings).contains("IIS"));
}

#[test]
fn does_not_inherit_manager_metadata_from_outside_the_selected_checkout() {
    let outer = TempTree::with_files(
        "disc-outside",
        &[
            ("package.json", r#"{"packageManager":"yarn@4.0.0"}"#),
            ("yarn.lock", ""),
            (
                "checkout/apps/web/package.json",
                r#"{"scripts":{"dev":"web dev"}}"#,
            ),
        ],
    );
    let result = discover_run_commands(&outer.join("checkout"), &DiscoveryOptions::default())
        .expect("discovery");
    assert_eq!(result.commands[0].executable.as_deref(), Some("npm"));
}

#[test]
fn requires_a_manager_selection_on_conflicting_lockfiles_and_never_copies_script_code() {
    let tree = TempTree::with_files(
        "disc-scripts",
        &[
            (
                "package.json",
                r#"{"scripts":{"dev":"echo secret-script","test":"test"}}"#,
            ),
            ("yarn.lock", ""),
            ("package-lock.json", ""),
        ],
    );
    let result = discover(&tree);
    assert!(result.commands.is_empty());
    assert!(joined(&result.warnings).to_lowercase().contains("conflict"));
    let selected = discover_run_commands(
        tree.path(),
        &DiscoveryOptions {
            manager: Some(RunManager::Npm),
            ..Default::default()
        },
    )
    .expect("discovery");
    let args: Vec<Vec<String>> = selected
        .commands
        .iter()
        .filter_map(|c| c.args.clone())
        .collect();
    assert_eq!(
        args,
        vec![
            vec!["run".to_string(), "dev".into()],
            vec!["run".to_string(), "test".into()]
        ]
    );
    assert!(!format!("{:?}", selected.commands).contains("secret-script"));
}

#[cfg(windows)]
#[test]
fn rejects_explicit_symlink_config_escaping_checkout() {
    let tree = TempTree::new("disc-escape");
    let outside = TempTree::with_files(
        "disc-escape-outside",
        &[("package.json", r#"{"scripts":{"dev":"bad"}}"#)],
    );
    tree.link_dir("external", outside.path());
    let result = discover_run_commands(
        tree.path(),
        &DiscoveryOptions {
            config: Some("external/package.json".into()),
            ..Default::default()
        },
    );
    let message = result
        .expect_err("symlink config")
        .to_string()
        .to_lowercase();
    assert!(message.contains("outside") || message.contains("symlink"));
}

#[test]
fn keeps_explicit_custom_commands_and_drops_traversal_malformed_and_oversized_entries() {
    let good =
        json!({ "id": "custom:test", "name": "Test", "cwd": ".", "shellCommand": "npm test" });
    let evil =
        json!({ "id": "evil", "name": "Test", "cwd": "../other", "shellCommand": "npm test" });
    let nul = json!({ "id": "null", "name": "Test", "cwd": ".", "shellCommand": "a\u{0}b" });
    let value =
        json!([{ "projectId": "p", "folder": "/repo", "commands": [good.clone(), evil, nul] }]);
    let overrides = sanitize_run_overrides(&value);
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0].project_id, "p");
    assert_eq!(overrides[0].folder, "/repo");
    assert_eq!(overrides[0].commands.len(), 1);
    assert_eq!(overrides[0].commands[0].id, "custom:test");
    assert!(sanitize_run_overrides(&serde_json::Value::Null).is_empty());
}
