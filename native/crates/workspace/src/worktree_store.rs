//! The state a worktree flow keeps between calls: the main checkout lookups and the checkouts waiting for their setup.

use crate::worktree_roots::MainCheckouts;
use crate::worktree_setup_pending::PendingWorktrees;

/// The main checkout cache and the pending registry, passed together to the flows that create worktrees.
#[derive(Debug)]
pub struct WorktreeStore {
    pub main: MainCheckouts,
    pub pending: PendingWorktrees,
}

impl WorktreeStore {
    /// A store with an empty cache around the given registry.
    pub fn new(pending: PendingWorktrees) -> Self {
        Self {
            main: MainCheckouts::new(),
            pending,
        }
    }
}
