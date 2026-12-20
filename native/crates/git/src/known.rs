//! Decides whether a folder is one the user configured as a project, or a linked worktree of one.

use crate::paths::{contains_or_same, real_path, resolve_path, same_path};
use crate::process::{run_git, QUICK_TIMEOUT};
use std::path::{Path, PathBuf};

/// A configured project: its id and the folder it lives in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFolder {
    pub id: String,
    pub folder: String,
}

/// The git common directory of a checkout, resolved to its real location.
fn common_dir(folder: &Path) -> Option<PathBuf> {
    let output = run_git(
        folder,
        &["rev-parse", "--git-common-dir", "--git-dir"],
        QUICK_TIMEOUT,
    )
    .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.split('\n').map(str::trim);
    let common = lines.next().filter(|line| !line.is_empty())?;
    let git_dir = lines.next().filter(|line| !line.is_empty())?;
    let real_common = real_path(&folder.join(common))?;
    real_path(&folder.join(git_dir))?;
    Some(real_common)
}

fn worktree_checkouts_contain(root: &Path, target: &Path) -> bool {
    let Ok(output) = run_git(
        root,
        &["worktree", "list", "--porcelain", "-z"],
        QUICK_TIMEOUT,
    ) else {
        return false;
    };
    String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter_map(|field| field.strip_prefix("worktree "))
        .filter_map(|checkout| real_path(Path::new(checkout)))
        .any(|checkout| contains_or_same(&checkout, target))
}

/// The folder when it is a configured project, inside one, or a linked git worktree of one; otherwise None.
/// Every file action goes through this so the UI cannot point the app at an arbitrary directory.
pub fn known_project_folder(projects: &[ProjectFolder], folder: &str) -> Option<String> {
    if folder.is_empty() || folder.contains('\0') {
        return None;
    }
    let target = real_path(&resolve_path(folder))?;
    let roots: Vec<PathBuf> = projects
        .iter()
        .filter_map(|project| real_path(&resolve_path(&project.folder)))
        .collect();
    if roots.iter().any(|root| contains_or_same(root, &target)) {
        return Some(folder.to_string());
    }
    let mine = common_dir(&target)?;
    for root in &roots {
        let Some(theirs) = common_dir(root) else {
            continue;
        };
        if same_path(&theirs, &mine) && worktree_checkouts_contain(root, &target) {
            return Some(folder.to_string());
        }
    }
    None
}
