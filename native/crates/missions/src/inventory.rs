//! Reads a registered project's committed files for planning: the repository root, its base commit and the paths a task may own.

use std::path::{Path, PathBuf};

use crate::git::{git_text, is_oid};
use crate::model::allowed_path;
use crate::paths::{canonical, same_location};
use crate::planning::Inventory;
use crate::provider::worker_environment;

/// Most committed files a plan may draw from.
pub const PLANNING_FILE_LIMIT: usize = 30_000;

/// A project the person registered: its id and folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRef {
    pub id: String,
    pub folder: PathBuf,
}

fn env() -> Vec<(String, String)> {
    worker_environment(&|name| std::env::var(name).ok(), "")
}

/// The repository top-level folder for a path, when the path is inside a repository.
pub fn repo_top(folder: &Path) -> Option<PathBuf> {
    let text = git_text(
        folder,
        &["rev-parse", "--show-toplevel"],
        &env(),
        crate::git::GIT_TIMEOUT,
    )
    .ok()?;
    let line = text.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

/// Reads the inventory of a registered project. Errors are the sentences to show the person.
pub fn read_inventory(projects: &[ProjectRef], id: &str) -> Result<Inventory, String> {
    let project = projects
        .iter()
        .find(|p| p.id == id)
        .ok_or("Choose a registered project.")?;
    let root = canonical(&project.folder).ok_or("Choose a registered project.")?;
    let top = repo_top(&root).ok_or("Choose the repository root.")?;
    if !same_location(&top, &root) {
        return Err("Choose the repository root.".into());
    }
    let env = env();
    let head = git_text(
        &root,
        &["rev-parse", "--verify", "HEAD^{commit}"],
        &env,
        crate::git::GIT_TIMEOUT,
    )
    .map(|v| v.trim().to_string())
    .map_err(|_| "Commit a base revision first.".to_string())?;
    if !is_oid(&head) {
        return Err("Commit a base revision first.".into());
    }
    let tree = git_text(
        &root,
        &["ls-tree", "-rz", &head],
        &env,
        crate::git::GIT_TIMEOUT,
    )
    .map_err(|_| "Could not inspect the committed files.".to_string())?;
    let files: Vec<String> = tree
        .split('\0')
        .filter(|row| row.starts_with("100644 blob ") || row.starts_with("100755 blob "))
        .filter_map(|row| row.split_once('\t').map(|(_, path)| path.to_string()))
        .filter(|path| allowed_path(path))
        .collect();
    if files.len() > PLANNING_FILE_LIMIT {
        return Err("Repository exceeds the planning limit.".into());
    }
    Ok(Inventory {
        root: root.to_string_lossy().into_owned(),
        head,
        files,
    })
}
