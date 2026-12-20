//! Ported from tests/unit/worktreeGroups.test.ts: a git worktree counts under the project whose checkout it is.

use dawsha_recap::work_worktrees::{
    group_worktree_projects, main_checkout_of, normalize_folder, ProjectGroup, WorkProject,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn project(id: &str, name: &str, folder: &str) -> WorkProject {
    WorkProject {
        id: id.to_string(),
        name: name.to_string(),
        folder: folder.to_string(),
    }
}

fn group(root: &str, worktree: Option<&str>) -> ProjectGroup {
    ProjectGroup {
        root_id: root.to_string(),
        worktree: worktree.map(str::to_string),
    }
}

fn base_projects() -> Vec<WorkProject> {
    vec![
        project("dawsha", "Dawsha", "C:/work/dawsha"),
        project("wt", "dawsha-wt-180-design", "C:/work/dawsha-wt-180-design"),
        project("other", "Other", "C:/work/other"),
    ]
}

fn main_of(folder: &str) -> Option<String> {
    if folder.to_lowercase().starts_with("c:/work/dawsha") {
        return Some("C:/work/dawsha".to_string());
    }
    (folder == "C:/work/other").then(|| "C:/work/other".to_string())
}

#[test]
fn counts_a_worktree_under_the_project_whose_checkout_it_is_and_names_it_by_its_folder() {
    let groups = group_worktree_projects(&base_projects(), main_of);
    assert_eq!(groups["wt"], group("dawsha", Some("dawsha-wt-180-design")));
    assert_eq!(groups["dawsha"], group("dawsha", None));
    assert_eq!(groups["other"], group("other", None));
}

#[test]
fn compares_folders_without_regard_to_slashes_trailing_slashes_or_drive_letter_case() {
    let projects = vec![
        project("a", "A", "c:\\work\\app\\"),
        project("b", "B", "C:/work/app-wt"),
    ];
    let groups = group_worktree_projects(&projects, |folder| {
        folder
            .ends_with("app-wt")
            .then(|| "C:\\work\\app".to_string())
    });
    assert_eq!(groups["b"], group("a", Some("app-wt")));
}

#[test]
fn keeps_a_worktree_on_its_own_when_its_main_checkout_is_not_a_configured_project() {
    let projects = vec![project("wt", "Solo", "C:/elsewhere/solo")];
    let groups = group_worktree_projects(&projects, |_| Some("C:/elsewhere/missing".to_string()));
    assert_eq!(groups["wt"], group("wt", None));
}

#[test]
fn keeps_a_project_that_is_not_a_git_checkout_on_its_own() {
    let projects = vec![project("plain", "Plain", "C:/notes")];
    let groups = group_worktree_projects(&projects, |_| None);
    assert_eq!(groups["plain"], group("plain", None));
}

#[test]
fn normalizes_separators_trailing_slashes_and_windows_drive_case() {
    assert_eq!(normalize_folder("C:\\Work\\App\\"), "c:/work/app");
    assert_eq!(normalize_folder("/home/me/app/"), "/home/me/app");
    assert_eq!(normalize_folder("/"), "/");
    assert_eq!(normalize_folder("\\\\Server\\Share"), "//server/share");
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-worktree-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a scratch folder");
    // CI temp folders can be 8.3 short names (RUNNER~1); git reports long ones.
    dawsha_git::real_path(&dir).expect("the scratch folder's real path")
}

fn git(folder: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(folder)
        .env("GIT_AUTHOR_NAME", "Work Test")
        .env("GIT_AUTHOR_EMAIL", "work@example.invalid")
        .env("GIT_COMMITTER_NAME", "Work Test")
        .env("GIT_COMMITTER_EMAIL", "work@example.invalid")
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?} failed");
}

#[test]
fn finds_the_main_checkout_of_a_linked_worktree_and_nothing_outside_a_repository() {
    let root = scratch("repo");
    let main = root.join("main");
    fs::create_dir_all(&main).expect("the main checkout");
    git(&main, &["init", "-b", "main"]);
    git(&main, &["commit", "--allow-empty", "-m", "init"]);
    let linked = root.join("linked");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-b",
            "wt-branch",
            linked.to_str().expect("a UTF-8 path"),
        ],
    );

    let found =
        main_checkout_of(linked.to_str().expect("a UTF-8 path")).expect("the main checkout");
    assert_eq!(
        normalize_folder(&found),
        normalize_folder(&main.to_string_lossy())
    );
    assert_eq!(
        main_checkout_of(root.join("plain").to_str().expect("a UTF-8 path")),
        None
    );
}
