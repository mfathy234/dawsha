//! Checks the file list a turn asks to act on: repository-relative, inside the root, never under `.git`.

use std::path::{Component, Path, PathBuf};

/// Most paths one request may name.
pub const MAX_PATHS: usize = 200;

fn repo_path(root: &Path, path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let absolute = Path::new(path).is_absolute() || path.len() > 2 && path.as_bytes()[1] == b':';
    if !absolute && path.split('/').any(|part| part == "..") {
        return None;
    }
    let full: PathBuf = if absolute {
        PathBuf::from(path)
    } else {
        root.join(path)
    };
    let rest = full.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for component in rest.components() {
        match component {
            Component::Normal(part) => {
                let text = part.to_str()?;
                if text.eq_ignore_ascii_case(".git") {
                    return None;
                }
                parts.push(text.to_string());
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Unique repository-relative paths with forward slashes. Any path outside the root or under `.git` fails the whole request.
pub fn normalize_restore_paths(root: &Path, paths: &[String]) -> Result<Vec<String>, String> {
    if paths.is_empty() || paths.len() > MAX_PATHS {
        return Err("No files to restore.".to_string());
    }
    let mut out: Vec<String> = Vec::new();
    for path in paths {
        let clean = repo_path(root, path)
            .ok_or_else(|| format!("Not a file inside this repository: {path}"))?;
        if !out.contains(&clean) {
            out.push(clean);
        }
    }
    Ok(out)
}
