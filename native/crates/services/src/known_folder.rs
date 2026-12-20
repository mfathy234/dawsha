//! The gate that decides whether a folder belongs to a configured project before any file or run operation touches it (main/knownFolder.ts).
//! Linked git worktrees are not recognised here yet; a folder counts when it is a project root or sits inside one.

use std::path::PathBuf;

use crate::run_paths::plain_path;

/// A configured project and its folder on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFolder {
    pub id: String,
    pub folder: String,
}

/// The canonical path of `folder` when it is a project root or inside one; `None` otherwise.
pub fn known_project_folder(projects: &[ProjectFolder], folder: &str) -> Option<PathBuf> {
    if folder.is_empty() || folder.contains('\0') {
        return None;
    }
    let target = plain_path(std::fs::canonicalize(folder).ok()?);
    let accepted = projects.iter().any(|project| {
        std::fs::canonicalize(&project.folder)
            .map(|root| target.starts_with(plain_path(root)))
            .unwrap_or(false)
    });
    accepted.then_some(target)
}
