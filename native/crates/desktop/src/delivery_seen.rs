//! The review comments Dawsha has already shown for each pull request, kept in the native data folder. As in Dawsha 1, a pull
//! request's unread comments are its comment total minus the total seen when it was last marked reviewed.

use crate::delivery_ui::PrRow;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file in the native data folder that keeps the seen totals.
pub const SEEN_FILE: &str = "delivery-comments-seen.json";

/// The seen comment total of each pull request, keyed by its URL.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeenComments {
    counts: BTreeMap<String, u64>,
}

impl SeenComments {
    /// Reads the file's text. Entries that are not a URL with a whole number are dropped; text that is not an object gives none.
    pub fn parse(text: &str) -> Self {
        let Ok(Value::Object(entries)) = serde_json::from_str::<Value>(text) else {
            return Self::default();
        };
        let counts = entries
            .into_iter()
            .filter(|(url, _)| !url.trim().is_empty())
            .filter_map(|(url, count)| count.as_u64().map(|count| (url, count)))
            .collect();
        Self { counts }
    }

    /// The file's text: a JSON object from each URL to its seen total.
    pub fn to_json(&self) -> String {
        let entries: Map<String, Value> = self
            .counts
            .iter()
            .map(|(url, count)| (url.clone(), Value::from(*count)))
            .collect();
        serde_json::to_string_pretty(&Value::Object(entries)).unwrap_or_else(|_| "{}".to_string())
    }

    /// The comments of a pull request not seen yet: its total minus the seen total, never below zero.
    pub fn unread(&self, url: &str, new_comments: u64) -> u64 {
        let seen = self.counts.get(url).copied().unwrap_or(0);
        new_comments.saturating_sub(seen)
    }

    /// Records the total as seen, so only comments added after it count as unread.
    pub fn mark_read(&mut self, url: &str, new_comments: u64) {
        self.counts.insert(url.to_string(), new_comments);
    }
}

/// The rows with their new-comment column replaced by the unread count, as the Delivery table shows it.
pub fn unread_rows(rows: Vec<PrRow>, seen: &SeenComments) -> Vec<PrRow> {
    rows.into_iter()
        .map(|row| PrRow {
            new_comments: seen.unread(&row.url, row.new_comments),
            ..row
        })
        .collect()
}

/// Where the seen totals are kept: the native data folder.
pub fn seen_path() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join(SEEN_FILE)
}

/// Reads the seen totals. A missing or unreadable file gives none, so every comment counts as unread.
pub fn load_seen(path: &Path) -> SeenComments {
    std::fs::read_to_string(path)
        .map(|text| SeenComments::parse(&text))
        .unwrap_or_default()
}

/// Writes the seen totals, creating the folder first.
pub fn save_seen(path: &Path, seen: &SeenComments) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, seen.to_json())
}
