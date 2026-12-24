//! The saved-version model of local history and the caps that keep it small: entries, age and bytes per file, and bytes per project.

use serde::{Deserialize, Serialize};

const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// The largest text one saved version may hold.
pub const MAX_SNAPSHOT_BYTES: usize = 1024 * 1024;
/// The most bytes one project's history may hold on disk before the oldest files go.
pub const PROJECT_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// Who saved a version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistorySource {
    You,
    Agent,
    Git,
    Buffer,
    Disk,
}

/// One saved version of a project file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub at: u64,
    pub source: HistorySource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub text: String,
}

/// The limits one file's saved versions stay within.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryCaps {
    pub max_entries: usize,
    pub max_age_ms: u64,
    pub max_bytes: usize,
}

/// The caps of one file: 200 versions, 30 days, 8 MB.
pub const FILE_CAPS: HistoryCaps = HistoryCaps {
    max_entries: 200,
    max_age_ms: 30 * DAY_MS,
    max_bytes: 8 * 1024 * 1024,
};

fn size_of(entry: &HistoryEntry) -> usize {
    entry.text.len()
}

/// Keeps the newest entries within the age, count and size caps. The newest entry is always kept. `entries` are oldest first;
/// the result is too, in the same order.
pub fn prune_entries(entries: &[HistoryEntry], now: u64, caps: &HistoryCaps) -> Vec<HistoryEntry> {
    let fresh: Vec<HistoryEntry> = entries
        .iter()
        .filter(|entry| now.saturating_sub(entry.at) <= caps.max_age_ms)
        .cloned()
        .collect();
    let base: Vec<HistoryEntry> = if fresh.is_empty() {
        entries.iter().rev().take(1).rev().cloned().collect()
    } else {
        fresh
    };
    let kept = &base[base.len().saturating_sub(caps.max_entries)..];
    let mut bytes = 0usize;
    let mut out: Vec<HistoryEntry> = Vec::new();
    for entry in kept.iter().rev() {
        bytes += size_of(entry);
        if bytes > caps.max_bytes && !out.is_empty() {
            break;
        }
        out.insert(0, entry.clone());
    }
    out
}
