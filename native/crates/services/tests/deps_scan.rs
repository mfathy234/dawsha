//! Finds package projects in a checkout folder: manifests, lock files, skipped folders and links (main/depsRunner.ts detectProjectsIn).

mod common;

use common::TempTree;
use dawsha_services::deps_outdated::DepsManager;
use dawsha_services::deps_scan::detect_projects_in;

#[test]
fn a_checkout_yields_its_projects_and_skips_build_folders() {
    let tree = TempTree::with_files(
        "deps-scan",
        &[
            ("package.json", "{}"),
            ("web/yarn.lock", ""),
            ("web/package.json", "{}"),
            ("node_modules/left/package.json", "{}"),
            ("src/Api/Api.csproj", "<Project/>"),
            ("py/requirements.txt", "requests\n"),
            ("notes.md", "text"),
        ],
    );
    let projects = detect_projects_in(tree.path());
    let found: Vec<(DepsManager, String)> = projects
        .iter()
        .map(|project| (project.manager, project.file.clone()))
        .collect();
    assert_eq!(
        found,
        vec![
            (DepsManager::Npm, "package.json".to_string()),
            (DepsManager::Pip, "py/requirements.txt".to_string()),
            (DepsManager::Dotnet, "src/Api/Api.csproj".to_string()),
            (DepsManager::Yarn, "web/package.json".to_string()),
        ]
    );
}

#[test]
fn a_missing_folder_has_no_projects() {
    let tree = TempTree::new("deps-empty");
    assert!(detect_projects_in(&tree.join("does-not-exist")).is_empty());
    assert!(detect_projects_in(tree.path()).is_empty());
}

#[test]
fn folders_deeper_than_three_levels_are_not_read() {
    let tree = TempTree::with_files(
        "deps-depth",
        &[("a/b/c/d/package.json", "{}"), ("a/b/c/package.json", "{}")],
    );
    let files: Vec<String> = detect_projects_in(tree.path())
        .into_iter()
        .map(|project| project.file)
        .collect();
    assert_eq!(files, vec!["a/b/c/package.json"]);
}
