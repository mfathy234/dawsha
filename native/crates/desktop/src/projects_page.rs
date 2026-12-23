//! The Projects page's view-model: what git says about each folder, and the words of a row.

use dawsha_core::local_path::is_local;
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

/// What git says about one project folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The branch checked out, when the folder is a repository.
    pub branch: Option<String>,
    /// The main checkout, when the folder is a worktree of another folder.
    pub main: Option<String>,
}

/// Reads the facts of every folder that is on this PC. Runs git, so never on the window's thread.
pub fn read_facts(folders: &[String]) -> HashMap<String, Facts> {
    let mut checkouts = dawsha_workspace::MainCheckouts::new();
    folders
        .iter()
        .filter(|folder| !folder.is_empty() && is_local(Path::new(folder)))
        .map(|folder| {
            let branch = dawsha_git::repo_status(folder)
                .ok()
                .and_then(|status| status.info.branch);
            let main = checkouts
                .main_checkout_of(folder, Instant::now())
                .filter(|main| !crate::recent::same(main, folder));
            (folder.clone(), Facts { branch, main })
        })
        .collect()
}

/// `text` with its middle left out, so both ends of a path stay readable.
pub fn middle(text: &str, limit: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_string();
    }
    let keep = limit.saturating_sub(1);
    let head = keep.div_ceil(2);
    let start: String = chars[..head].iter().collect();
    let end: String = chars[chars.len() - (keep - head)..].iter().collect();
    format!("{start}…{end}")
}

/// How long ago a time in Unix milliseconds was.
pub fn age(at: i64, now: i64) -> String {
    let minutes = (now - at).max(0) / 60_000;
    match minutes {
        0 => "just now".to_string(),
        1..=59 => format!("{minutes}m ago"),
        60..=1439 => format!("{}h ago", minutes / 60),
        _ => format!("{}d ago", minutes / 1440),
    }
}

/// The date of a time, as "14 Dec, 09:30".
pub fn when(at: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(at)
        .single()
        .map_or_else(String::new, |time| time.format("%e %b, %H:%M").to_string())
}
