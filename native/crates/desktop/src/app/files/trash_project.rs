//! Safely validates a project-relative path before sending it to the system Recycle Bin.

use dawsha_git::{fold_case, real_path, run_git, QUICK_TIMEOUT};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 20_000;

/// Moves a path inside one of the supplied known project folders through an injected bin operation.
pub fn trash_project_path(
    projects: &[String],
    folder: &str,
    path: &str,
    move_to_bin: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let known = known_project(projects, folder)?;
    let _validated = trash_target(&known, path)?;
    let target = trash_target(&known, path)?;
    move_to_bin(&target)
}

fn known_project(projects: &[String], folder: &str) -> Result<PathBuf, String> {
    let actual = real_path(Path::new(folder)).ok_or_else(|| "Not a project folder.".to_string())?;
    for project in projects {
        let Some(root) = real_path(Path::new(project)) else {
            continue;
        };
        if fold_case(&root) == fold_case(&actual) || dawsha_git::inside_root(&root, &actual) {
            return Ok(actual);
        }
        let Ok(worktrees) = run_git(&root, &["worktree", "list", "--porcelain"], QUICK_TIMEOUT)
        else {
            continue;
        };
        for line in String::from_utf8_lossy(&worktrees.stdout).lines() {
            let Some(path) = line.strip_prefix("worktree ") else {
                continue;
            };
            let Some(checkout) = real_path(Path::new(path)) else {
                continue;
            };
            if fold_case(&checkout) == fold_case(&actual)
                || dawsha_git::inside_root(&checkout, &actual)
            {
                return Ok(actual);
            }
        }
    }
    Err("Not a project folder.".to_string())
}

fn trash_target(root: &Path, value: &str) -> Result<PathBuf, String> {
    if value.is_empty()
        || value.contains('\0')
        || value.contains('\\')
        || value.contains(':')
        || Path::new(value).is_absolute()
    {
        return Err(crate::system_words::on(
            "Invalid path for the Recycle Bin.",
            "Invalid path for the Trash.",
        )
        .to_string());
    }
    let parts: Vec<&str> = value.split('/').collect();
    if parts.iter().any(|part| {
        part.is_empty() || *part == "." || *part == ".." || part.eq_ignore_ascii_case(".git")
    }) {
        return Err(crate::system_words::on(
            "Cannot move the checkout root or Git metadata to the Recycle Bin.",
            "Cannot move the checkout root or Git metadata to the Trash.",
        )
        .to_string());
    }
    if cfg!(windows)
        && parts
            .iter()
            .any(|part| part.ends_with('.') || part.ends_with(' '))
    {
        return Err("Ambiguous Windows path cannot be moved to the Recycle Bin.".to_string());
    }
    if root.components().any(|part| {
        part.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(".git")
    }) {
        return Err(crate::system_words::on(
            "Cannot move Git metadata to the Recycle Bin.",
            "Cannot move Git metadata to the Trash.",
        )
        .to_string());
    }
    let mut full = root.to_path_buf();
    for part in &parts {
        full.push(part);
        let entry =
            fs::symlink_metadata(&full).map_err(|_| "This path no longer exists.".to_string())?;
        if entry.file_type().is_symlink() {
            return Err(crate::system_words::on(
                "Cannot move symbolic links or paths through them to the Recycle Bin.",
                "Cannot move symbolic links or paths through them to the Trash.",
            )
            .to_string());
        }
    }
    let actual =
        real_path(&full).ok_or_else(|| "Could not resolve this path safely.".to_string())?;
    if !dawsha_git::inside_root(root, &actual) || fold_case(root) == fold_case(&actual) {
        return Err("Path is outside the checkout or names the checkout root.".to_string());
    }
    validate_tree(&full)?;
    Ok(full)
}

fn validate_tree(path: &Path) -> Result<(), String> {
    let mut pending = vec![path.to_path_buf()];
    let mut visited = 0usize;
    while let Some(candidate) = pending.pop() {
        visited = visited.saturating_add(1);
        if visited > MAX_ENTRIES {
            return Err(
                "This folder is too large to validate safely. Choose a smaller folder.".to_string(),
            );
        }
        let info = fs::symlink_metadata(&candidate)
            .map_err(|_| "Could not validate this folder safely.".to_string())?;
        if info.file_type().is_symlink() {
            return Err(crate::system_words::on("This folder contains a symbolic link and cannot be safely moved to the Recycle Bin.", "This folder contains a symbolic link and cannot be safely moved to the Trash.").to_string());
        }
        if info.is_dir() {
            for entry in fs::read_dir(candidate)
                .map_err(|_| "Could not validate this folder safely.".to_string())?
            {
                let entry =
                    entry.map_err(|_| "Could not validate this folder safely.".to_string())?;
                if entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(".git")
                {
                    return Err(crate::system_words::on(
                        "This folder contains Git metadata and cannot be moved to the Recycle Bin.",
                        "This folder contains Git metadata and cannot be moved to the Trash.",
                    )
                    .to_string());
                }
                pending.push(entry.path());
                if pending.len().saturating_add(visited) > MAX_ENTRIES {
                    return Err(
                        "This folder is too large to validate safely. Choose a smaller folder."
                            .to_string(),
                    );
                }
            }
        }
    }
    Ok(())
}
