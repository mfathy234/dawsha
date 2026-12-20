mod common;

use common::{git, make_plain_repo, temp_folder};
use dawsha_git::{known_project_folder, ProjectFolder};
use std::fs;

fn project(id: &str, folder: &str) -> ProjectFolder {
    ProjectFolder {
        id: id.into(),
        folder: folder.into(),
    }
}

#[test]
fn accepts_a_configured_project_with_a_trailing_slash_and_other_casing_on_windows() {
    let repo = make_plain_repo("known-project")
        .to_string_lossy()
        .into_owned();
    let projects = [project("p", &repo)];
    assert_eq!(known_project_folder(&projects, &repo), Some(repo.clone()));
    assert_eq!(
        known_project_folder(&projects, &format!("{repo}/")),
        Some(format!("{repo}/"))
    );
    if cfg!(windows) {
        assert!(known_project_folder(&projects, &repo.to_uppercase()).is_some());
    }
}

#[test]
fn refuses_folders_that_are_not_projects_and_bad_input() {
    let repo = make_plain_repo("known-refuse")
        .to_string_lossy()
        .into_owned();
    let other = temp_folder("known-other").to_string_lossy().into_owned();
    let projects = [project("p", &repo)];
    assert_eq!(known_project_folder(&projects, &other), None);
    assert_eq!(
        known_project_folder(&projects, &format!("{repo}/missing")),
        None
    );
    assert_eq!(known_project_folder(&[], &repo), None);
    assert_eq!(known_project_folder(&projects, ""), None);
    assert_eq!(known_project_folder(&projects, "bad\0path"), None);
}

#[test]
fn accepts_a_linked_worktree_of_a_project_but_not_a_separate_repo() {
    let repo = make_plain_repo("known-worktree");
    let wt = temp_folder("known-wt-holder").join("wt");
    git(
        &repo,
        &["worktree", "add", "-q", "-b", "side", &wt.to_string_lossy()],
    );
    let repo_text = repo.to_string_lossy().into_owned();
    let wt_text = wt.to_string_lossy().into_owned();
    assert_eq!(
        known_project_folder(&[project("p", &repo_text)], &wt_text),
        Some(wt_text.clone())
    );
    assert_eq!(
        known_project_folder(&[project("p", &wt_text)], &repo_text),
        Some(repo_text.clone())
    );
    let stranger = make_plain_repo("known-stranger")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        known_project_folder(&[project("p", &repo_text)], &stranger),
        None
    );
    assert!(fs::metadata(&wt).is_ok());
}
