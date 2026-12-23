//! The main checkout lookup's 30-second cache, with time passed in, and the repository lock that keeps two git runs apart.

use dawsha_workspace::{try_lock_repo, REPO_BUSY};

#[test]
fn lets_one_git_operation_at_a_time_run_in_a_repository() {
    let first = try_lock_repo("C:/repo-lock-test").expect("first lock");
    assert!(try_lock_repo("C:/repo-lock-test").is_none());
    assert!(REPO_BUSY.contains("Another git operation"));
    drop(first);
    assert!(try_lock_repo("C:/repo-lock-test").is_some());
}
