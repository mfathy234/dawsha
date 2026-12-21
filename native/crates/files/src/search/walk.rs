//! The bounded walk behind find in files, for folders git does not list: it skips dependency and build folders, binaries, links and big files.

use super::request::{matches_include, Matcher, SearchRequest};
use super::{search_text_until, SearchFile, SearchMatch, MAX_MATCHES, MAX_PER_FILE};
use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::time::Instant;

/// The most files one walk opens.
pub const WALK_MAX_FILES: usize = 5_000;
/// The biggest file one walk reads.
pub const WALK_MAX_BYTES: u64 = 1024 * 1024;
const SKIPPED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".svelte-kit",
    "target",
    "bin",
    "obj",
    "coverage",
    ".turbo",
    ".vite",
    ".cache",
    "__pycache__",
    ".venv",
    "release",
];
const BINARY_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "icns", "pdf", "zip", "gz", "tgz", "7z",
    "rar", "exe", "dll", "so", "dylib", "node", "wasm", "woff", "woff2", "ttf", "otf", "eot",
    "mp3", "mp4", "mov", "webm", "class", "jar", "pdb", "lock",
];

/// Whether a folder is skipped by the walk.
pub fn skipped_dir(name: &str) -> bool {
    SKIPPED_DIRS.contains(&name)
}

/// Whether a file name has the extension of a binary type, so it is not searched.
pub fn skipped_file(name: &str) -> bool {
    match name.rfind('.') {
        Some(dot) if dot > 0 => {
            BINARY_EXTENSIONS.contains(&name[dot + 1..].to_lowercase().as_str())
        }
        _ => false,
    }
}

/// What the walk found, with whether it stopped early.
pub struct WalkOutcome {
    pub files: Vec<SearchFile>,
    pub total: usize,
    pub truncated: bool,
}

/// Searches the folder's text files in name order, within the file and time budgets.
pub fn walk_search(
    folder: &Path,
    request: &SearchRequest,
    matcher: &Matcher,
    deadline: Instant,
) -> WalkOutcome {
    let mut files: Vec<SearchFile> = Vec::new();
    let mut total = 0usize;
    let mut visited = 0usize;
    let mut truncated = false;
    let mut pending: VecDeque<String> = VecDeque::from([String::new()]);
    'dirs: while let Some(dir) = pending.pop_front() {
        if Instant::now() > deadline {
            truncated = true;
            break;
        }
        let Ok(read) = fs::read_dir(folder.join(&dir)) else {
            continue;
        };
        let mut entries: Vec<fs::DirEntry> = read.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !skipped_dir(&name) {
                    pending.push_back(path);
                }
                continue;
            }
            if !kind.is_file()
                || skipped_file(&name)
                || !matches_include(&path, &request.include, "")
            {
                continue;
            }
            visited += 1;
            if visited > WALK_MAX_FILES || Instant::now() > deadline {
                truncated = true;
                break 'dirs;
            }
            let Some(hit) = search_one(folder, &path, matcher, total, deadline) else {
                continue;
            };
            if hit.expired {
                truncated = true;
            }
            if hit.file.matches.is_empty() {
                if hit.expired {
                    break 'dirs;
                }
                continue;
            }
            total += hit.count;
            files.push(hit.file);
            if total >= MAX_MATCHES || hit.expired {
                truncated = true;
                break 'dirs;
            }
        }
    }
    WalkOutcome {
        files: files
            .into_iter()
            .filter(|file| !file.matches.is_empty())
            .collect(),
        total,
        truncated,
    }
}

struct FileHit {
    file: SearchFile,
    count: usize,
    expired: bool,
}

fn search_one(
    folder: &Path,
    path: &str,
    matcher: &Matcher,
    total: usize,
    deadline: Instant,
) -> Option<FileHit> {
    let full = folder.join(path);
    let size = fs::metadata(&full).ok()?.len();
    if size > WALK_MAX_BYTES {
        return None;
    }
    let bytes = fs::read(&full).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes);
    let (found, expired): (Vec<SearchMatch>, bool) =
        search_text_until(&text, matcher, MAX_PER_FILE, Some(deadline));
    let room = MAX_MATCHES.saturating_sub(total);
    let count = found.len();
    let matches: Vec<SearchMatch> = found.into_iter().take(room).collect();
    Some(FileHit {
        file: SearchFile {
            path: path.to_string(),
            matches,
        },
        count,
        expired,
    })
}
