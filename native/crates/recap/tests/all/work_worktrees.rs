//! Ported from tests/unit/worktreeGroups.test.ts: a git worktree counts under the project whose checkout it is.

use dawsha_recap::work_worktrees::{group_worktree_projects, ProjectGroup, WorkProject};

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
