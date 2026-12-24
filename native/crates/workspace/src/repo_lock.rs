//! One git operation at a time per repository inside this process, so a cleanup and a commit cannot race in the same folder.

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The message a caller gets when another git operation holds the repository.
pub const REPO_BUSY: &str = "Another git operation is still running in this folder.";

static LOCKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Holds the lock for one repository until dropped.
#[derive(Debug)]
pub struct RepoLock {
    root: String,
}

fn table() -> MutexGuard<'static, Option<HashSet<String>>> {
    LOCKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the lock for `root`, or None when another operation already holds it.
pub fn try_lock_repo(root: &str) -> Option<RepoLock> {
    let mut held = table();
    let set = held.get_or_insert_with(HashSet::new);
    if set.contains(root) {
        return None;
    }
    set.insert(root.to_string());
    Some(RepoLock {
        root: root.to_string(),
    })
}

impl Drop for RepoLock {
    fn drop(&mut self) {
        if let Some(set) = table().as_mut() {
            set.remove(&self.root);
        }
    }
}
