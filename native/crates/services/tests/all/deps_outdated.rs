//! Outdated-package parsers, commands, project detection and wording (shared/depsOutdated.ts and tests/unit/depsOutdated.test.ts).

use std::fs;
use std::path::PathBuf;

use dawsha_services::deps_outdated::{
    detect_projects, display_command, parse_npm_outdated, safe_package, update_commands, BumpKind,
    DepsManager, UpdateTarget,
};

fn fixture(name: &str) -> String {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "tests",
        "fixtures",
        "deps",
        name,
    ]
    .iter()
    .collect();
    fs::read_to_string(path).expect("fixture present")
}

fn target(name: &str, version: &str) -> UpdateTarget {
    UpdateTarget {
        name: name.into(),
        version: version.into(),
    }
}

fn names(rows: &[dawsha_services::deps_outdated::OutdatedPackage]) -> Vec<String> {
    rows.iter().map(|row| row.name.clone()).collect()
}

#[test]
fn npm_report_keeps_array_entries_and_missing_installs() {
    let rows = parse_npm_outdated(&fixture("npm-outdated.json"));
    assert_eq!(
        names(&rows),
        vec!["@angular/core", "left-pad", "rxjs", "typescript"]
    );
    assert_eq!(rows[0].current.as_deref(), Some("19.2.4"));
    assert_eq!(rows[0].wanted.as_deref(), Some("19.2.9"));
    assert_eq!(rows[0].latest, "20.0.1");
    assert_eq!(rows[0].change, BumpKind::Major);
    assert_eq!(rows[1].current, None);
    assert_eq!(rows[1].change, BumpKind::Other);
    assert_eq!(rows[3].change, BumpKind::Minor);
}

#[test]
fn update_commands_for_each_manager() {
    let targets = [target("@angular/core", "20.0.1"), target("rxjs", "7.8.2")];
    assert_eq!(
        display_command(
            &update_commands(DepsManager::Npm, "package.json", &targets).expect("npm")[0]
        ),
        "npm install @angular/core@20.0.1 rxjs@7.8.2"
    );
    assert_eq!(
        display_command(
            &update_commands(DepsManager::Pnpm, "package.json", &targets).expect("pnpm")[0]
        ),
        "pnpm update @angular/core@20.0.1 rxjs@7.8.2"
    );
    assert_eq!(
        display_command(
            &update_commands(DepsManager::Yarn, "package.json", &targets).expect("yarn")[0]
        ),
        "yarn upgrade @angular/core@20.0.1 rxjs@7.8.2"
    );
    let dotnet: Vec<String> = update_commands(
        DepsManager::Dotnet,
        "Api/Api.csproj",
        &[target("Serilog", "4.0.0"), target("Dapper", "2.1.35")],
    )
    .expect("dotnet")
    .iter()
    .map(display_command)
    .collect();
    assert_eq!(
        dotnet,
        vec![
            "dotnet add Api/Api.csproj package Serilog --version 4.0.0",
            "dotnet add Api/Api.csproj package Dapper --version 2.1.35"
        ]
    );
    let pip = update_commands(
        DepsManager::Pip,
        "requirements.txt",
        &[target("requests", "2.32.3")],
    )
    .expect("pip");
    assert_eq!(
        display_command(&pip[0]),
        "python -m pip install --upgrade requests==2.32.3"
    );
    assert!(update_commands(DepsManager::Npm, "package.json", &[])
        .expect("empty")
        .is_empty());
}

#[test]
fn names_and_versions_that_could_read_as_options_or_shell_are_refused() {
    for bad in [
        target("--global", "1.0.0"),
        target("a;rm -rf", "1.0.0"),
        target("a&b", "1.0.0"),
        target("ok", "1.0.0 && calc"),
        target("ok", "-1"),
        target("", "1"),
    ] {
        assert!(
            update_commands(DepsManager::Npm, "package.json", std::slice::from_ref(&bad)).is_err(),
            "{bad:?}"
        );
    }
    assert!(safe_package(DepsManager::Npm, "@scope/pkg", "1.0.0-beta.1"));
    assert!(safe_package(
        DepsManager::Dotnet,
        "Microsoft.Extensions.Logging",
        "8.0.0"
    ));
    assert!(!safe_package(DepsManager::Npm, &"a".repeat(215), "1.0.0"));
}

#[test]
fn projects_are_found_per_manifest_with_the_manager_from_the_lock_file() {
    let files: Vec<String> = [
        "package.json",
        "pnpm-lock.yaml",
        "web/package.json",
        "web/yarn.lock",
        "api/package.json",
        "src/Api/Api.csproj",
        "py/requirements.txt",
        "py/pyproject.toml",
        "tools/pyproject.toml",
        "readme.md",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let projects = detect_projects(&files);
    let found: Vec<(DepsManager, String)> = projects
        .iter()
        .map(|project| (project.manager, project.file.clone()))
        .collect();
    assert_eq!(
        found,
        vec![
            (DepsManager::Npm, "api/package.json".to_string()),
            (DepsManager::Pnpm, "package.json".to_string()),
            (DepsManager::Pip, "py/requirements.txt".to_string()),
            (DepsManager::Dotnet, "src/Api/Api.csproj".to_string()),
            (DepsManager::Pip, "tools/pyproject.toml".to_string()),
            (DepsManager::Yarn, "web/package.json".to_string()),
        ]
    );
    let root = projects
        .iter()
        .find(|project| project.file == "package.json")
        .expect("root project");
    assert_eq!(
        (root.dir.as_str(), root.label.as_str()),
        ("", "package.json")
    );
}
