//! A per-checkout lock: builds of one checkout take turns, so run, debug, watch and test never fight over bin and obj (buildLane.ts).

use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

type Busy = Arc<(Mutex<HashSet<String>>, Condvar)>;

/// Holds the lane of one checkout until dropped.
pub struct LaneGuard {
    busy: Busy,
    key: String,
}

impl Drop for LaneGuard {
    fn drop(&mut self) {
        let (set, changed) = &*self.busy;
        lock(set).remove(&self.key);
        changed.notify_all();
    }
}

fn lock(set: &Mutex<HashSet<String>>) -> MutexGuard<'_, HashSet<String>> {
    set.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Checkout keys compare the way the file system does: separators unified, trailing slashes dropped, case folded on Windows.
pub fn lane_key(key: &str) -> String {
    let slashed = key.replace('\\', "/");
    let trimmed = slashed.trim_end_matches('/');
    if cfg!(windows) {
        trimmed.to_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// Lets one job per checkout run at a time; other checkouts are not held up.
#[derive(Clone, Default)]
pub struct BuildLane {
    busy: Busy,
}

impl BuildLane {
    /// A lane with nothing held.
    pub fn new() -> Self {
        Self::default()
    }

    /// Waits until the checkout is free, then holds it until the guard is dropped.
    pub fn acquire(&self, key: &str) -> LaneGuard {
        let name = lane_key(key);
        let (set, changed) = &*self.busy;
        let mut held = lock(set);
        while held.contains(&name) {
            held = changed
                .wait(held)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        held.insert(name.clone());
        LaneGuard {
            busy: Arc::clone(&self.busy),
            key: name,
        }
    }

    /// Runs `job` while holding the checkout's lane.
    pub fn run<T>(&self, key: &str, job: impl FnOnce() -> T) -> T {
        let _guard = self.acquire(key);
        job()
    }

    /// True when a job holds the checkout's lane.
    pub fn busy(&self, key: &str) -> bool {
        lock(&self.busy.0).contains(&lane_key(key))
    }
}
