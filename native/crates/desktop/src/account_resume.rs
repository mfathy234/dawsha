//! Which Claude tabs continue a conversation when they restart after an account switch.

use std::collections::HashSet;

/// One Claude tab about to restart: the conversation it runs, if known, and its folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreTab {
    /// The conversation the tab resumes by id.
    pub session_id: Option<String>,
    /// The folder the tab runs in.
    pub folder: String,
}

/// A comparable form of a folder path: forward slashes, no trailing slash, and lower case for
/// Windows paths, which ignore case.
pub fn folder_key(folder: &str) -> String {
    let slashed = folder.replace('\\', "/");
    let trimmed = slashed.trim_end_matches('/');
    let key = if trimmed.is_empty() { "/" } else { trimmed };
    let mut start = key.chars();
    let drive = matches!((start.next(), start.next()), (Some(letter), Some(':')) if letter.is_ascii_alphabetic());
    if drive || key.starts_with("//") {
        key.to_lowercase()
    } else {
        key.to_string()
    }
}

/// Whether each tab resumes. A tab without an id resumes with `--continue`, the latest conversation
/// in its folder, so only one per folder may, and none where another tab resumes by id there.
pub fn restore_resume_flags(tabs: &[RestoreTab]) -> Vec<bool> {
    let mut continued: HashSet<String> = tabs
        .iter()
        .filter(|tab| tab.session_id.is_some())
        .map(|tab| folder_key(&tab.folder))
        .collect();
    tabs.iter()
        .map(|tab| tab.session_id.is_some() || continued.insert(folder_key(&tab.folder)))
        .collect()
}
