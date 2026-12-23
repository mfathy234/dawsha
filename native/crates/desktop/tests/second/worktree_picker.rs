use dawsha_desktop::worktree_picker::{branch_name_problem, pick_rows, BranchList, PickRow};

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
