//! The files of a project: git's list for a repository (tracked and untracked, minus ignored files), or a walk for a folder outside git.

use dawsha_git::{repo_root, run_git, QUICK_TIMEOUT};
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::path::Path;

/// The most files listed for a repository.
pub const MAX_LISTED: usize = 200_000;
const MAX_WALKED: usize = 5_000;
const SKIPPED_DIRS: [&str; 2] = [".git", "node_modules"];

/// The listed files, relative to the repository root (or the folder outside git), with the project's own prefix inside its repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFiles {
    pub files: Vec<String>,
    pub truncated: bool,
    pub repo: bool,
    pub prefix: String,
}

struct Walked {
    files: Vec<String>,
    truncated: bool,
}

fn walk(folder: &Path) -> Walked {
    let mut files = Vec::new();
    let mut pending = VecDeque::from([String::new()]);
    while let Some(dir) = pending.pop_front() {
        let Ok(entries) = fs::read_dir(folder.join(&dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            };
            if kind.is_dir() {
                if !SKIPPED_DIRS.contains(&name.as_str()) {
                    pending.push_back(path);
                }
            } else if kind.is_file() {
                files.push(path);
                if files.len() >= MAX_WALKED {
                    return Walked {
                        files,
                        truncated: true,
                    };
                }
            }
        }
    }
    Walked {
        files,
        truncated: false,
    }
}

fn listed_in_repo(root: &Path, scope: &str) -> Result<ProjectFiles, String> {
    let pathspec = if scope.is_empty() { "." } else { scope };
    let output = run_git(
        root,
        &[
            "ls-files",
            "-z",
            "-c",
            "-o",
            "--exclude-standard",
            "--",
            pathspec,
        ],
        QUICK_TIMEOUT,
    )?;
    let all: BTreeSet<String> = String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .map(str::to_string)
        .collect();
    let truncated = all.len() > MAX_LISTED;
    let files = all.into_iter().take(MAX_LISTED).collect();
    Ok(ProjectFiles {
        files,
        truncated,
        repo: true,
        prefix: scope.to_string(),
    })
}

/// Every file of the project. Git's own list is used inside a repository, so ignored files stay out; the prefix is the
/// project folder's place inside its repository, so a sub folder project lists only its own files.
pub fn project_files(folder: &str) -> Result<ProjectFiles, String> {
    if folder.is_empty() {
        return Err("No project folder.".to_string());
    }
    let Some(root) = repo_root(folder) else {
        let walked = walk(Path::new(folder));
        let mut files = walked.files;
        files.sort();
        return Ok(ProjectFiles {
            files,
            truncated: walked.truncated,
            repo: false,
            prefix: String::new(),
        });
    };
    let scope = run_git(
        Path::new(folder),
        &["rev-parse", "--show-prefix"],
        QUICK_TIMEOUT,
    )
    .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
    .unwrap_or_default();
    let scope = scope.strip_suffix('/').unwrap_or(&scope).to_string();
    listed_in_repo(Path::new(&root), &scope)
}
