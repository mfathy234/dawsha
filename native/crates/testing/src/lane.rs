//! A per-key lock: builds of one checkout take turns, so a run, a discovery and a watch never fight over bin and obj.

use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// Builds of one key (a folder) take turns. Different keys never wait for each other.
#[derive(Debug, Default)]
pub struct BuildLane {
    held: Mutex<HashSet<String>>,
    free: Condvar,
}

/// Holds one key of a [`BuildLane`]; the key is released when the guard is dropped.
#[derive(Debug)]
pub struct LaneGuard {
    lane: Arc<BuildLane>,
    key: String,
}

impl Drop for LaneGuard {
    fn drop(&mut self) {
        let mut held = lock(&self.lane.held);
        held.remove(&self.key);
        self.lane.free.notify_all();
    }
}

fn lock(mutex: &Mutex<HashSet<String>>) -> MutexGuard<'_, HashSet<String>> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The key as the lane compares it: slashes unified, trailing slash dropped, lower case off Linux.
pub fn lane_key(key: &str) -> String {
    let slashed = key.replace('\\', "/");
    let trimmed = slashed.trim_end_matches('/').to_owned();
    if cfg!(target_os = "linux") {
        trimmed
    } else {
        trimmed.to_lowercase()
    }
}

impl BuildLane {
    /// Waits until no build holds `key`, then holds it until the returned guard is dropped.
    pub fn acquire(self: &Arc<Self>, key: &str) -> LaneGuard {
        let name = lane_key(key);
        let mut held = lock(&self.held);
        while held.contains(&name) {
            held = self
                .free
                .wait(held)
                .unwrap_or_else(|poison| poison.into_inner());
        }
        held.insert(name.clone());
        LaneGuard {
            lane: Arc::clone(self),
            key: name,
        }
    }

    /// Whether a build of `key` is running now.
    pub fn busy(&self, key: &str) -> bool {
        lock(&self.held).contains(&lane_key(key))
    }
}
