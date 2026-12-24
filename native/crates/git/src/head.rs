//! Reads the current branch from `.git/HEAD` directly, following a worktree's `.git` file, so no git process is needed.

use crate::paths::{normalize_lexically, resolve_path};
use dawsha_core::local_path::is_local;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_LEVELS: usize = 40;
const BRANCH_PREFIX: &str = "refs/heads/";
const SHORT_ID_LENGTH: usize = 7;

/// The branch a HEAD file names, a short commit id when it is detached, or None when it says something else.
pub fn parse_head(content: &str) -> Option<String> {
    let text = content.trim();
    if let Some(reference) = text.strip_prefix("ref:") {
        return reference
            .trim()
            .strip_prefix(BRANCH_PREFIX)
            .filter(|name| !name.is_empty())
            .map(str::to_string);
    }
    let is_full_id = (text.len() == 40 || text.len() == 64)
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    is_full_id.then(|| text.chars().take(SHORT_ID_LENGTH).collect())
}

/// The folder a `.git` file points to ("gitdir: ../.git/worktrees/x"), resolved against the folder that holds the file.
pub fn parse_gitdir_file(content: &str, holder: &Path) -> Option<PathBuf> {
    let target = content
        .lines()
        .find_map(|line| line.strip_prefix("gitdir:").map(str::trim))
        .filter(|target| !target.is_empty())?;
    let target = Path::new(target);
    // Reading through a network share would make Windows send the login proof to that host.
    if !is_local(target) {
        return None;
    }
    Some(if target.is_absolute() {
        normalize_lexically(target)
    } else {
        normalize_lexically(&holder.join(target))
    })
}

fn git_dir_of(folder: &Path) -> Option<PathBuf> {
    let mut dir = resolve_path(&folder.to_string_lossy());
    for _ in 0..MAX_LEVELS {
        let candidate = dir.join(".git");
        match fs::metadata(&candidate) {
            Ok(info) if info.is_dir() => return Some(candidate),
            Ok(info) if info.is_file() => {
                let content = fs::read_to_string(&candidate).ok()?;
                return parse_gitdir_file(&content, &dir);
            }
            _ => {}
        }
        let parent = dir.parent()?.to_path_buf();
        if parent == dir {
            return None;
        }
        dir = parent;
    }
    None
}

/// The branch (or short commit id) of the checkout that holds `folder`, read from HEAD; None when it cannot tell,
/// so git should be asked instead.
pub fn read_head_branch(folder: &Path) -> Option<String> {
    let git_dir = git_dir_of(folder)?;
    let content = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    parse_head(&content)
}
