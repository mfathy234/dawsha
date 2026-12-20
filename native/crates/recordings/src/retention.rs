//! Which recordings to delete: those past the keep window, then the oldest until the total fits the size cap.

use crate::format::DAY_MS;
use std::collections::HashSet;

/// One recording as retention sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetentionEntry {
    /// Recording id.
    pub id: String,
    /// Total bytes of the cast and sidecar.
    pub bytes: u64,
    /// Newest file time in milliseconds.
    pub updated_at: i64,
}

/// The ids to delete, oldest first. Protected (live) ids are never chosen.
pub fn select_retention(
    entries: &[RetentionEntry],
    now: i64,
    keep_days: i64,
    max_bytes: u64,
    protected: &HashSet<String>,
) -> Vec<String> {
    let cutoff = now - keep_days * DAY_MS;
    let mut doomed: HashSet<&str> = entries
        .iter()
        .filter(|e| !protected.contains(&e.id) && e.updated_at < cutoff)
        .map(|e| e.id.as_str())
        .collect();
    let mut total: u64 = entries
        .iter()
        .filter(|e| !doomed.contains(e.id.as_str()))
        .fold(0, |sum, e| sum.saturating_add(e.bytes));
    let mut oldest_first: Vec<&RetentionEntry> = entries.iter().collect();
    oldest_first.sort_by(|a, b| {
        a.updated_at
            .cmp(&b.updated_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    for entry in &oldest_first {
        if total <= max_bytes {
            break;
        }
        if doomed.contains(entry.id.as_str()) || protected.contains(&entry.id) {
            continue;
        }
        doomed.insert(entry.id.as_str());
        total = total.saturating_sub(entry.bytes);
    }
    oldest_first
        .iter()
        .filter(|e| doomed.contains(e.id.as_str()))
        .map(|e| e.id.clone())
        .collect()
}
