//! Outdated-package parsers, commands, project detection and wording (shared/depsOutdated.ts and tests/unit/depsOutdated.test.ts).

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use dawsha_services::deps_outdated::{
    ago_text, bump_kind, check_command, detect_projects, detect_projects_up_to, display_command,
    names_of, npm_outdated_error, parse_dotnet_outdated, parse_npm_outdated, parse_outdated,
    parse_pip_outdated, parse_yarn_outdated, requirement_names, safe_package, update_commands,
    BumpKind, DepsManager, UpdateTarget,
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
fn bump_kind_compares_the_numeric_parts() {
    assert_eq!(bump_kind(Some("19.2.4"), "20.0.1"), BumpKind::Major);
    assert_eq!(bump_kind(Some("5.7.2"), "5.8.3"), BumpKind::Minor);
    assert_eq!(bump_kind(Some("7.8.1"), "7.8.2"), BumpKind::Patch);
    assert_eq!(bump_kind(Some("^1.2.3"), "1.2.3"), BumpKind::Other);
    assert_eq!(bump_kind(None, "1.0.0"), BumpKind::Other);
    assert_eq!(bump_kind(Some("1.0.0"), "latest"), BumpKind::Other);
    assert_eq!(bump_kind(Some("2.28"), "2.32.3.post1"), BumpKind::Minor);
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
fn empty_or_broken_npm_output_is_nothing_outdated() {
    assert!(parse_npm_outdated("").is_empty());
    assert!(parse_npm_outdated("npm ERR! network").is_empty());
    assert!(parse_npm_outdated("[]").is_empty());
}

#[test]
fn npm_error_json_gives_its_summary() {
    assert_eq!(
        npm_outdated_error(r#"{"error":{"summary":"ENOTFOUND registry"}}"#),
        Some("ENOTFOUND registry".to_string())
    );
    assert_eq!(
        npm_outdated_error(r#"{"error":{"detail":"d"}}"#),
        Some("d".to_string())
    );
    assert_eq!(
        npm_outdated_error(r#"{"error":{}}"#),
        Some("The check failed.".to_string())
    );
    assert_eq!(npm_outdated_error("not json"), None);
    assert_eq!(npm_outdated_error("[1]"), None);
}

#[test]
fn yarn_table_is_read_from_its_line_per_object_output() {
    let rows = parse_yarn_outdated(&fixture("yarn-outdated.txt"));
    let shown = rows
        .iter()
        .map(|row| {
            (
                row.name.as_str(),
                row.current.as_deref(),
                row.wanted.as_deref(),
                row.latest.as_str(),
                row.change,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        shown,
        vec![
            (
                "vite",
                Some("6.1.0"),
                Some("6.1.3"),
                "6.1.3",
                BumpKind::Patch
            ),
            (
                "zod",
                Some("3.22.4"),
                Some("3.22.5"),
                "4.0.0",
                BumpKind::Major
            ),
        ]
    );
}

#[test]
fn dotnet_rows_come_once_per_package_and_skip_current_ones() {
    let rows = parse_dotnet_outdated(&fixture("dotnet-outdated.txt"));
    assert_eq!(
        names(&rows),
        vec!["Newtonsoft.Json", "Serilog.AspNetCore", "System.Text.Json"]
    );
    assert_eq!(rows[0].current.as_deref(), Some("12.0.1"));
    assert_eq!(rows[0].wanted.as_deref(), Some("13.0.3"));
    assert_eq!(rows[0].change, BumpKind::Major);
    assert_eq!(rows[2].current.as_deref(), Some("6.0.0"));
    assert_eq!(rows[2].latest, "8.0.4");
}

#[test]
fn pip_keeps_only_the_packages_a_requirements_file_names() {
    assert_eq!(
        parse_pip_outdated(&fixture("pip-outdated.json"), None).len(),
        3
    );
    let only = requirement_names("# deps\nrequests==2.28.0  # pinned\ndjango>=4.2\n-r other.txt\n");
    let mut sorted: Vec<String> = only.iter().cloned().collect();
    sorted.sort();
    assert_eq!(sorted, vec!["django", "requests"]);
    assert_eq!(
        names(&parse_pip_outdated(
            &fixture("pip-outdated.json"),
            Some(&only)
        )),
        vec!["Django", "requests"]
    );
    assert!(parse_pip_outdated("nope", None).is_empty());
    assert!(parse_pip_outdated("", None).is_empty());
}

#[test]
fn outdated_parsing_routes_by_manager() {
    assert_eq!(
        parse_outdated(DepsManager::Pnpm, &fixture("npm-outdated.json"), None).len(),
        4
    );
    assert_eq!(
        parse_outdated(DepsManager::Dotnet, &fixture("dotnet-outdated.txt"), None).len(),
        3
    );
    let empty: HashSet<String> = HashSet::new();
    assert_eq!(
        parse_outdated(
            DepsManager::Pip,
            &fixture("pip-outdated.json"),
            Some(&empty)
        )
        .len(),
        3
    );
}

#[test]
fn check_commands_per_manager() {
    let npm = check_command(DepsManager::Npm, "package.json");
    assert_eq!(
        (npm.program, npm.args),
        ("npm", vec!["outdated".to_string(), "--json".to_string()])
    );
    assert_eq!(
        check_command(DepsManager::Dotnet, "src/App.csproj").args,
        vec!["list", "src/App.csproj", "package", "--outdated"]
    );
    assert_eq!(
        check_command(DepsManager::Pip, "requirements.txt").program,
        "python"
    );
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
fn an_argument_with_a_space_or_quote_is_quoted_for_display() {
    let command = dawsha_services::deps_outdated::DepsCommand {
        program: "npm",
        args: vec!["install".into(), "a b".into(), "q\"x".into()],
    };
    assert_eq!(display_command(&command), "npm install \"a b\" \"q\\\"x\"");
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

#[test]
fn the_project_count_is_capped() {
    let files: Vec<String> = (0..30).map(|i| format!("p{i}/package.json")).collect();
    assert_eq!(detect_projects_up_to(&files, 5).len(), 5);
    assert_eq!(detect_projects(&files).len(), 12);
}

#[test]
fn wording_names_packages_and_says_how_long_ago() {
    assert_eq!(names_of(&["rxjs".into()]), "rxjs");
    assert_eq!(names_of(&["rxjs".into(), "zod".into()]), "rxjs and zod");
    assert_eq!(
        names_of(&["a".into(), "b".into(), "c".into(), "d".into()]),
        "a, b and 2 more"
    );
    assert_eq!(ago_text(1000, 1000 + 30_000), "just now");
    assert_eq!(ago_text(0, 5 * 60_000 + 10), "5 min ago");
}
