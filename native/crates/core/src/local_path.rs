//! The rule that keeps file calls away from network shares and Windows device names.

use std::path::{Component, Path, PathBuf};

/// Links followed before a path is given up on.
const HOPS_MAX: usize = 32;

/// Returns whether a path stays on this PC, judged from its text alone without any file call.
///
/// Network shares (`\\host`), device names (`\\.\`), `\??\` and verbatim paths that are not a drive
/// are refused with either slash. Relative paths and `\\?\C:\` paths are allowed.
pub fn is_local(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('/', "\\");
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return is_drive(rest) && !rest.split('\\').any(|part| part == "..");
    }
    !text.starts_with(r"\\") && !text.starts_with(r"\??\")
}

/// Whether resolving `path` stays on this PC. Each link on the way is read, not followed, so a link to a
/// network share is refused before the share is touched. A missing part ends the walk.
pub fn stays_local(path: &Path) -> bool {
    let mut path = path.to_path_buf();
    for _ in 0..HOPS_MAX {
        if !is_local_target(&path) {
            return false;
        }
        match first_link(&path) {
            Some(followed) => path = followed,
            None => return true,
        }
    }
    false
}

/// A junction can name a volume of this PC by its GUID, which reads like a device name.
fn is_local_target(path: &Path) -> bool {
    let text = path.to_string_lossy();
    is_local(path) || text.starts_with(r"\\?\Volume{")
}

/// `path` with its first link replaced by what the link names; None when it has no link.
fn first_link(path: &Path) -> Option<PathBuf> {
    let mut walked = PathBuf::new();
    let mut parts = path.components();
    while let Some(part) = parts.next() {
        walked.push(part);
        if !matches!(part, Component::Normal(_)) {
            continue;
        }
        if !std::fs::symlink_metadata(&walked).ok()?.is_symlink() {
            continue;
        }
        let target = std::fs::read_link(&walked).ok()?;
        walked.pop();
        return Some(walked.join(target).join(parts.as_path()));
    }
    None
}

fn is_drive(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.next() == Some(':')
        && matches!(chars.next(), None | Some('\\'))
}
