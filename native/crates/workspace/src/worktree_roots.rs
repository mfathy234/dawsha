//! The main checkout of the repository a folder belongs to, looked up through git and kept for 30 seconds.

use dawsha_git::{run_git, QUICK_TIMEOUT};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(30);

/// A cache of main checkout lookups. Callers pass the time, so the expiry is testable.
#[derive(Debug, Default)]
pub struct MainCheckouts {
    entries: HashMap<String, (Instant, Option<String>)>,
}

impl MainCheckouts {
    /// Creates an empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// The main checkout of the repository `folder` belongs to, or None when the folder is not a git checkout.
    pub fn main_checkout_of(&mut self, folder: &str, now: Instant) -> Option<String> {
        if let Some((at, found)) = self.entries.get(folder) {
            if now.saturating_duration_since(*at) < TTL {
                return found.clone();
            }
        }
        let found = lookup_main(folder);
        self.entries
            .insert(folder.to_string(), (now, found.clone()));
        found
    }
}

fn lookup_main(folder: &str) -> Option<String> {
    let output = run_git(
        Path::new(folder),
        &["worktree", "list", "--porcelain", "-z"],
        QUICK_TIMEOUT,
    )
    .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.split('\0')
        .find_map(|field| field.strip_prefix("worktree "))
        .map(str::to_string)
}
