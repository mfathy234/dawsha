//! Walks a project for the manifests and lockfiles the setup-command detection reads, within fixed folder and entry limits.

use crate::worktree_include::WORKTREE_SKIP_DIRS;
use crate::worktree_setup_detect::SetupFile;
use std::fs;
use std::path::Path;

const MAX_DEPTH: usize = 8;
const MAX_ENTRIES: usize = 20_000;
const MAX_CONTENT_BYTES: u64 = 64 * 1024;
const TOO_MANY_FILES: &str = "This project has too many files to detect setup commands safely. Enter the setup command yourself.";

const MANIFESTS: [&str; 19] = [
    "package.json",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    ".yarnrc.yml",
    "bun.lockb",
    "bun.lock",
    "requirements.txt",
    "uv.lock",
    "poetry.lock",
    "pipfile.lock",
    "cargo.lock",
    "go.sum",
    "gemfile.lock",
    "composer.lock",
    "pubspec.lock",
    "pubspec.yaml",
    "gradlew",
];

fn is_manifest(name: &str) -> bool {
    let lower = name.to_lowercase();
    MANIFESTS.contains(&lower.as_str())
        || lower == "pom.xml"
        || ["sln", "slnx", "csproj", "fsproj", "vsproj"]
            .iter()
            .any(|ext| lower.ends_with(&format!(".{ext}")))
}

fn reads_content(name: &str) -> bool {
    matches!(name, "package.json" | ".yarnrc.yml" | "pubspec.yaml")
}

#[derive(Default)]
struct Walk {
    found: Vec<SetupFile>,
    visited: usize,
}

fn is_skipped(name: &str) -> bool {
    WORKTREE_SKIP_DIRS.contains(&name.to_lowercase().as_str())
}

fn walk(folder: &Path, prefix: &str, depth: usize, state: &mut Walk) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    let entries = fs::read_dir(folder).map_err(|error| error.to_string())?;
    for entry in entries.flatten() {
        state.visited += 1;
        if state.visited > MAX_ENTRIES {
            return Err(TOO_MANY_FILES.to_string());
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let path = entry.path();
        if kind.is_dir() {
            if name == ".venv" || name == "venv" {
                for executable in ["Scripts/python.exe", "bin/python"] {
                    if path.join(executable).exists() {
                        state.found.push(SetupFile {
                            path: format!("{rel}/{executable}"),
                            content: None,
                        });
                    }
                }
            }
            if is_skipped(&name) || path.join(".git").exists() {
                continue;
            }
            walk(&path, &rel, depth + 1, state)?;
        } else if kind.is_file() && is_manifest(&name) {
            let content = match fs::metadata(&path) {
                Ok(info) if reads_content(&name) && info.len() <= MAX_CONTENT_BYTES => {
                    Some(fs::read_to_string(&path).map_err(|error| error.to_string())?)
                }
                _ => None,
            };
            state.found.push(SetupFile { path: rel, content });
        }
    }
    Ok(())
}

/// Every manifest and lockfile under a checkout, skipping dependency folders and nested checkouts.
pub fn setup_files(root: &Path) -> Result<Vec<SetupFile>, String> {
    let mut state = Walk::default();
    walk(root, "", 0, &mut state)?;
    Ok(state.found)
}
