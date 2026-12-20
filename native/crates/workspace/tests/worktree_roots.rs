//! The main checkout lookup's 30-second cache, with time passed in, and the repository lock that keeps two git runs apart.

mod common;

use common::{repo_with_origin, temp_folder};
use dawsha_workspace::{try_lock_repo, MainCheckouts, REPO_BUSY};
use std::fs;
use std::time::{Duration, Instant};

#[test]
fn keeps_a_main_checkout_lookup_for_thirty_seconds() {
    let (repo, _origin) = repo_with_origin("roots-ttl");
    let folder = repo.to_string_lossy().into_owned();
    let start = Instant::now();
    let mut checkouts = MainCheckouts::new();
    let slashed = folder.replace('\\', "/");
    assert_eq!(
        checkouts
            .main_checkout_of(&folder, start)
            .map(|text| text.replace('\\', "/")),
        Some(slashed.clone())
    );
    fs::remove_dir_all(&repo).expect("remove repo");
    assert_eq!(
        checkouts
            .main_checkout_of(&folder, start + Duration::from_secs(29))
            .map(|text| text.replace('\\', "/")),
        Some(slashed)
    );
    assert_eq!(
        checkouts.main_checkout_of(&folder, start + Duration::from_secs(31)),
        None
    );
}

#[test]
fn reports_no_main_checkout_for_a_folder_outside_any_repository() {
    let folder = temp_folder("roots-plain");
    let mut checkouts = MainCheckouts::new();
    assert_eq!(
        checkouts.main_checkout_of(&folder.to_string_lossy(), Instant::now()),
        None
    );
}

#[test]
fn lets_one_git_operation_at_a_time_run_in_a_repository() {
    let first = try_lock_repo("C:/repo-lock-test").expect("first lock");
    assert!(try_lock_repo("C:/repo-lock-test").is_none());
    assert!(REPO_BUSY.contains("Another git operation"));
    drop(first);
    assert!(try_lock_repo("C:/repo-lock-test").is_some());
}
