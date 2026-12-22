//! Merging a worktree back and comparing two sides never lose work.

mod common;

use common::{commit_file, git, make_repo};
use dawsha_workspace::{
    compare_status, create_compare_worktrees, merge_overview, merge_worktree,
    remove_merged_worktree, PendingWorktrees, WorktreeStore,
};
use std::fs;
use std::path::Path;
use std::time::Instant;

fn store() -> WorktreeStore {
    WorktreeStore::new(PendingWorktrees::new(Vec::new(), Box::new(|_| {})))
}

#[test]
fn a_conflicting_merge_is_aborted_and_later_work_blocks_removal() {
    let repo = make_repo("merge-conflict");
    let sides = create_compare_worktrees(
        &mut store(),
        &repo.to_string_lossy(),
        "ab12cd34",
        Instant::now(),
    )
    .expect("two worktrees");
    let tree = Path::new(&sides[0].path);
    commit_file(tree, "README.md", "from the worktree\n");
    commit_file(&repo, "README.md", "from main\n");
    let before = git(&repo, &["rev-parse", "HEAD"]);

    merge_worktree(&sides[0].path).expect_err("conflict");

    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), before);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert_eq!(
        fs::read_to_string(tree.join("README.md")).expect("read"),
        "from the worktree\n"
    );

    let named = merge_overview(&sides[0].path).expect("overview");
    fs::write(tree.join("later.txt"), "new work\n").expect("write");
    remove_merged_worktree(&sides[0].path, named.ahead, named.worktree_dirty)
        .expect_err("the worktree grew after the confirmation");
    assert!(tree.join("later.txt").is_file());
    assert_eq!(
        compare_status(&repo.to_string_lossy(), &sides[0]).dirty_files,
        1
    );
}
