//! One walk of the checkout for the files run configurations come from. Links are not followed and
//! dependency and build folders are skipped, so a large repository is read whole and quickly.

use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

const SKIP: [&str; 12] = [
    "node_modules",
    "bin",
    "obj",
    "target",
    "dist",
    "build",
    "out",
    "coverage",
    "vendor",
    "__pycache__",
    "venv",
    "testresults",
];
const MAX_ENTRIES: usize = 200_000;
const MAX_DEPTH: usize = 12;
const BUDGET: Duration = Duration::from_secs(8);

/// Checkout-relative paths with forward slashes, sorted.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub projects: Vec<String>,
    pub packages: Vec<String>,
    pub crates: Vec<String>,
    pub launch: Vec<String>,
    pub limited: bool,
}

pub(crate) fn scan(root: &Path) -> Found {
    let mut found = Found::default();
    let deadline = Instant::now() + BUDGET;
    let mut seen = 0usize;
    let mut pending = VecDeque::from([(String::new(), 0usize)]);
    'folders: while let Some((folder, depth)) = pending.pop_front() {
        let Ok(entries) = fs::read_dir(root.join(&folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES || Instant::now() > deadline {
                found.limited = true;
                break 'folders;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if folder.is_empty() {
                name.clone()
            } else {
                format!("{folder}/{name}")
            };
            let lower = name.to_ascii_lowercase();
            if kind.is_dir() {
                if lower == ".vscode" {
                    let file = format!("{path}/launch.json");
                    if root.join(&file).is_file() {
                        found.launch.push(file);
                    }
                } else if !name.starts_with('.')
                    && !SKIP.contains(&lower.as_str())
                    && depth < MAX_DEPTH
                {
                    pending.push_back((path, depth + 1));
                }
            } else if kind.is_file() {
                if lower.ends_with(".csproj") {
                    found.projects.push(path);
                } else if lower == "package.json" {
                    found.packages.push(path);
                } else if lower == "cargo.toml" {
                    found.crates.push(path);
                }
            }
        }
    }
    found.projects.sort();
    found.packages.sort();
    found.crates.sort();
    found.launch.sort();
    found
}
