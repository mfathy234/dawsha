use dawsha_desktop::worktree_picker::{
    branch_name_problem, list_branches, pick_rows, BranchList, PickRow,
};
use std::path::PathBuf;

fn list() -> BranchList {
    BranchList {
        branches: vec!["main".into(), "feature/Login".into(), "فرع".into()],
        remotes: Vec::new(),
        current: Some("main".into()),
    }
}

#[test]
fn a_branch_name_follows_git_rules() {
    assert!(branch_name_problem("").is_some());
    assert!(branch_name_problem("-x").is_some());
    assert!(branch_name_problem("a..b").is_some());
    assert!(branch_name_problem("a b").is_some());
    assert!(branch_name_problem("a~b").is_some());
    assert!(branch_name_problem("x.lock").is_some());
    assert!(branch_name_problem("a@{b").is_some());
    assert_eq!(branch_name_problem("feature/ok-1"), None);
    assert_eq!(branch_name_problem("فرع-جديد"), None);
}

#[test]
fn an_empty_query_lists_every_branch_with_the_current_one_marked() {
    let rows = pick_rows(&list(), "");
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0],
        PickRow::Existing {
            name: "main".into(),
            current: true,
            remote: false
        }
    );
    assert_eq!(
        rows[1],
        PickRow::Existing {
            name: "feature/Login".into(),
            current: false,
            remote: false
        }
    );
}

#[test]
fn a_query_filters_ignoring_case_and_offers_a_new_name_last() {
    let rows = pick_rows(&list(), "LOGIN");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name(), "feature/Login");
    assert_eq!(rows[1], PickRow::New("LOGIN".into()));

    let rows = pick_rows(&list(), "new-task");
    assert_eq!(rows, vec![PickRow::New("new-task".into())]);
}

#[test]
fn a_remote_branch_is_available_for_a_worktree_on_the_existing_branch() {
    let mut branches = list();
    branches.remotes = vec!["origin/feature/Remote".into()];
    assert_eq!(
        pick_rows(&branches, "origin/feature/Remote"),
        vec![PickRow::Existing {
            name: "origin/feature/Remote".into(),
            current: false,
            remote: true,
        }]
    );
}

#[test]
fn an_existing_branch_is_not_offered_as_new_and_an_invalid_name_is_not_offered_at_all() {
    let rows = pick_rows(&list(), "main");
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows[0], PickRow::Existing { .. }));
    assert!(pick_rows(&list(), "bad..name").is_empty());
}

#[test]
fn a_folder_that_is_not_a_repository_has_no_branches_to_choose() {
    let root: PathBuf =
        std::env::temp_dir().join(format!("dawsha-m3-picker-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp folder");
    assert!(list_branches(&root.to_string_lossy()).is_err());
    let _ = std::fs::remove_dir_all(&root);
}
