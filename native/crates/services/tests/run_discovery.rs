//! Run discovery: framework detection, package manager inheritance, conflicts, bounds and symlink safety (runDiscovery.test.ts).

mod common;

use common::TempTree;
use dawsha_services::run_commands::{sanitize_run_overrides, RunManager};
use dawsha_services::run_discovery::{discover_run_commands, DetectedRuns, DiscoveryOptions};
use serde_json::json;

fn discover(tree: &TempTree) -> DetectedRuns {
    discover_run_commands(tree.path(), &DiscoveryOptions::default()).expect("discovery")
}

fn with_config(tree: &TempTree, config: &str) -> DetectedRuns {
    let options = DiscoveryOptions {
        config: Some(config.into()),
        ..Default::default()
    };
    discover_run_commands(tree.path(), &options).expect("discovery")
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

#[cfg(windows)]
#[test]
fn uses_one_canonical_checkout_root_when_an_alias_selects_a_nested_config() {
    let outer = TempTree::with_files(
        "disc-alias",
        &[
            (
                "checkout/package.json",
                r#"{"packageManager":"pnpm@9.0.0"}"#,
            ),
            (
                "checkout/apps/web/package.json",
                r#"{"scripts":{"dev":"web dev"}}"#,
            ),
        ],
    );
    let alias = outer.join("checkout-alias");
    outer.link_dir("checkout-alias", &outer.join("checkout"));
    let options = DiscoveryOptions {
        config: Some("apps/web/package.json".into()),
        ..Default::default()
    };
    let result = discover_run_commands(&alias, &options).expect("discovery");
    assert_eq!(result.commands.len(), 1);
    assert_eq!(result.commands[0].source, "apps/web/package.json");
    assert_eq!(result.commands[0].cwd, "apps/web");
    assert_eq!(result.commands[0].executable.as_deref(), Some("pnpm"));
    assert!(result.warnings.is_empty());
}

#[test]
fn offers_solution_build_test_and_distinct_runnable_projects_excluding_libraries_tests_and_expressions(
) {
    let tree = TempTree::with_files(
        "disc-solution",
        &[
            ("App.sln", ""),
            ("web/Web.csproj", r#"<Project Sdk="Microsoft.NET.Sdk.Web"/>"#),
            ("lib/Lib.csproj", "<Project/>"),
            ("test/Test.csproj", "<Project><OutputType>Exe</OutputType><IsTestProject>true</IsTestProject></Project>"),
            ("app/App.csproj", "<Project><OutputType>Exe</OutputType></Project>"),
            ("dynamic/Other.csproj", "<Project><OutputType>$(Kind)</OutputType></Project>"),
        ],
    );
    let result = discover(&tree);
    let runs: Vec<&str> = result
        .commands
        .iter()
        .filter(|c| {
            c.args
                .as_ref()
                .and_then(|a| a.first())
                .is_some_and(|x| x == "run")
        })
        .map(|c| c.source.as_str())
        .collect();
    assert_eq!(runs, ["app/App.csproj", "web/Web.csproj"]);
    let solution: Vec<&str> = result
        .commands
        .iter()
        .filter(|c| c.source == "App.sln")
        .filter_map(|c| c.args.as_ref().and_then(|a| a.first()).map(String::as_str))
        .collect();
    assert_eq!(solution, ["build", "test"]);
    assert!(
        joined(&result.warnings).to_lowercase().contains("complex")
            || joined(&result.warnings).contains("unresolved")
    );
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
fn makes_watch_noninteractive_and_forwards_launch_flags_after_the_separator() {
    let tree = TempTree::with_files(
        "disc-watch",
        &[
            ("App.csproj", r#"<Project Sdk="Microsoft.NET.Sdk.Web"/>"#),
            (
                "Properties/launchSettings.json",
                r#"{"profiles":{"Dev":{"commandName":"Project"}}}"#,
            ),
        ],
    );
    let result = discover(&tree);
    let watch = result.commands.iter().find(|c| {
        c.args
            .as_ref()
            .and_then(|a| a.first())
            .is_some_and(|x| x == "watch")
    });
    let expected: Vec<String> = [
        "watch",
        "--non-interactive",
        "--project",
        "App.csproj",
        "run",
        "--",
        "--launch-profile",
        "Dev",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(watch.and_then(|c| c.args.clone()), Some(expected));
}

#[test]
fn discovers_source_packages_and_apps_with_inherited_manager_and_preserves_root_scripts() {
    for (manager, lock) in [("pnpm", "pnpm-lock.yaml"), ("yarn", "yarn.lock")] {
        let declaration = format!(
            r#"{{"packageManager":"{manager}@9.0.0","scripts":{{"build":"workspace build"}}}}"#
        );
        let tree = TempTree::with_files(
            "disc-inherit",
            &[
                ("package.json", &declaration),
                (lock, ""),
                (
                    "packages/ui/package.json",
                    r#"{"scripts":{"dev":"ui dev"}}"#,
                ),
                (
                    "apps/web/package.json",
                    r#"{"scripts":{"start":"web start"}}"#,
                ),
                (
                    "packages/ui/node_modules/dependency/package.json",
                    r#"{"scripts":{"dev":"dependency"}}"#,
                ),
                (
                    "packages/ui/dist/package.json",
                    r#"{"scripts":{"dev":"generated"}}"#,
                ),
            ],
        );
        let result = discover(&tree);
        let summary: Vec<(String, String, String)> = result
            .commands
            .iter()
            .map(|c| {
                (
                    c.source.clone(),
                    c.executable.clone().unwrap_or_default(),
                    c.cwd.clone(),
                )
            })
            .collect();
        let expected = vec![
            (
                "apps/web/package.json".to_string(),
                manager.to_string(),
                "apps/web".to_string(),
            ),
            (
                "package.json".to_string(),
                manager.to_string(),
                ".".to_string(),
            ),
            (
                "packages/ui/package.json".to_string(),
                manager.to_string(),
                "packages/ui".to_string(),
            ),
        ];
        assert_eq!(summary, expected);
        assert!(result.warnings.is_empty());
        let explicit = with_config(&tree, "packages/ui/package.json");
        assert_eq!(explicit.commands[0].executable.as_deref(), Some(manager));
    }
}

#[test]
fn inherits_lockfile_only_managers_and_the_nearest_separately_managed_subtree() {
    let tree = TempTree::with_files(
        "disc-nearest",
        &[
            ("pnpm-lock.yaml", ""),
            ("apps/web/package.json", r#"{"scripts":{"dev":"web dev"}}"#),
            (
                "packages/tools/package.json",
                r#"{"packageManager":"yarn@4.0.0"}"#,
            ),
            ("packages/tools/yarn.lock", ""),
            (
                "packages/tools/cli/package.json",
                r#"{"scripts":{"start":"cli start"}}"#,
            ),
        ],
    );
    let result = discover(&tree);
    let pairs: Vec<(String, String)> = result
        .commands
        .iter()
        .map(|c| (c.source.clone(), c.executable.clone().unwrap_or_default()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("apps/web/package.json".to_string(), "pnpm".to_string()),
            (
                "packages/tools/cli/package.json".to_string(),
                "yarn".to_string()
            ),
        ]
    );
}

#[test]
fn requires_explicit_selection_for_inherited_conflicts_and_local_locks_conflicting_with_inherited_declarations(
) {
    let tree = TempTree::with_files(
        "disc-conflict",
        &[
            (
                "package.json",
                r#"{"packageManager":"pnpm@9.0.0","scripts":{"build":"workspace build"}}"#,
            ),
            ("pnpm-lock.yaml", ""),
            ("apps/web/package.json", r#"{"scripts":{"dev":"web dev"}}"#),
            ("apps/web/package-lock.json", ""),
        ],
    );
    let result = discover(&tree);
    let sources: Vec<&str> = result.commands.iter().map(|c| c.source.as_str()).collect();
    assert_eq!(sources, ["package.json"]);
    assert!(joined(&result.warnings).contains("apps/web/package.json: conflicting"));
    let explicit = discover_run_commands(
        tree.path(),
        &DiscoveryOptions {
            config: Some("apps/web/package.json".into()),
            manager: Some(RunManager::Pnpm),
            ..Default::default()
        },
    )
    .expect("discovery");
    assert_eq!(explicit.commands[0].executable.as_deref(), Some("pnpm"));
    std::fs::write(tree.join("yarn.lock"), "").expect("write yarn lock");
    let inherited = with_config(&tree, "apps/web/package.json");
    assert!(inherited.commands.is_empty());
    assert!(joined(&inherited.warnings)
        .to_lowercase()
        .contains("conflict"));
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
fn surfaces_ancestor_lockfile_conflicts_for_nested_packages_without_local_manager_metadata() {
    let tree = TempTree::with_files(
        "disc-ancestor",
        &[
            ("pnpm-lock.yaml", ""),
            ("yarn.lock", ""),
            ("apps/web/package.json", r#"{"scripts":{"dev":"web dev"}}"#),
        ],
    );
    let result = discover(&tree);
    assert!(result.commands.is_empty());
    assert!(joined(&result.warnings).contains("apps/web/package.json: conflicting"));
    let corrected = discover_run_commands(
        tree.path(),
        &DiscoveryOptions {
            manager: Some(RunManager::Yarn),
            ..Default::default()
        },
    )
    .expect("discovery");
    assert_eq!(corrected.commands[0].executable.as_deref(), Some("yarn"));
}

#[cfg(windows)]
#[test]
fn requires_explicit_correction_for_unsafe_ancestor_lockfile_metadata() {
    let tree = TempTree::with_files(
        "disc-unsafe",
        &[("apps/web/package.json", r#"{"scripts":{"dev":"web dev"}}"#)],
    );
    let outside = TempTree::new("disc-unsafe-outside");
    tree.link_dir("pnpm-lock.yaml", outside.path());
    let result = discover(&tree);
    assert!(result.commands.is_empty());
    assert!(joined(&result.warnings).to_lowercase().contains("unsafe"));
    let corrected = discover_run_commands(
        tree.path(),
        &DiscoveryOptions {
            manager: Some(RunManager::Npm),
            ..Default::default()
        },
    )
    .expect("discovery");
    assert_eq!(corrected.commands[0].executable.as_deref(), Some("npm"));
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

#[test]
fn obeys_bounds_and_permits_an_explicit_deeply_nested_config_inside_checkout() {
    let tree = TempTree::with_files(
        "disc-bounds",
        &[
            (
                "a/b/c/d/package.json",
                r#"{"scripts":{"start":"node server.js"}}"#,
            ),
            (
                "node_modules/evil/package.json",
                r#"{"scripts":{"dev":"bad"}}"#,
            ),
        ],
    );
    let bounded = discover_run_commands(
        tree.path(),
        &DiscoveryOptions {
            max_depth: Some(1),
            ..Default::default()
        },
    )
    .expect("discovery");
    assert!(bounded.limited);
    assert!(bounded.commands.is_empty());
    let explicit = with_config(&tree, "a/b/c/d/package.json");
    assert_eq!(explicit.commands.len(), 1);
    let escaping = discover_run_commands(
        tree.path(),
        &DiscoveryOptions {
            config: Some("../package.json".into()),
            ..Default::default()
        },
    );
    let message = escaping.expect_err("outside config").to_string();
    assert!(message.to_lowercase().contains("outside"));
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
