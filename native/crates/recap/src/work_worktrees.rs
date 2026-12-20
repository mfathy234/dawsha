//! Which project a session counts under: the project whose checkout a git worktree belongs to, with the worktree's folder name.

use dawsha_git::{run_git, QUICK_TIMEOUT};
use std::collections::HashMap;
use std::path::Path;

/// A configured project as the work report sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkProject {
    pub id: String,
    pub name: String,
    pub folder: String,
}

/// Where a project counts: its own id, or the project whose checkout it is a worktree of, with the worktree's folder name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectGroup {
    pub root_id: String,
    pub worktree: Option<String>,
}

/// A comparable form of a folder: forward slashes, no trailing slash, lower case for Windows drives and UNC paths.
pub fn normalize_folder(folder: &str) -> String {
    let slashed = folder.replace('\\', "/");
    let trimmed = slashed.trim_end_matches('/');
    let slashed = if trimmed.is_empty() {
        "/".to_string()
    } else {
        trimmed.to_string()
    };
    let mut leading = slashed.bytes();
    let drive = matches!(
        (leading.next(), leading.next()),
        (Some(letter), Some(b':')) if letter.is_ascii_alphabetic()
    );
    if drive || slashed.starts_with("//") {
        slashed.to_lowercase()
    } else {
        slashed
    }
}

fn folder_name(folder: &str) -> String {
    normalize_folder(folder)
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map_or_else(|| folder.to_string(), str::to_string)
}

/// Groups each project that is a git worktree of another project under that project. `main_of` gives the main checkout of a
/// folder's repository (None when the folder is not a checkout); a project whose main checkout is not a known project stays on its own.
pub fn group_worktree_projects(
    projects: &[WorkProject],
    main_of: impl Fn(&str) -> Option<String>,
) -> HashMap<String, ProjectGroup> {
    let by_folder: HashMap<String, &WorkProject> = projects
        .iter()
        .map(|project| (normalize_folder(&project.folder), project))
        .collect();
    projects
        .iter()
        .map(|project| {
            let root = main_of(&project.folder)
                .and_then(|main| by_folder.get(&normalize_folder(&main)).copied());
            let group = match root {
                Some(root) if root.id != project.id => ProjectGroup {
                    root_id: root.id.clone(),
                    worktree: Some(folder_name(&project.folder)),
                },
                _ => ProjectGroup {
                    root_id: project.id.clone(),
                    worktree: None,
                },
            };
            (project.id.clone(), group)
        })
        .collect()
}

/// The main checkout of the repository `folder` belongs to, or None when the folder is not a git checkout.
pub fn main_checkout_of(folder: &str) -> Option<String> {
    let out = run_git(
        Path::new(folder),
        &["worktree", "list", "--porcelain", "-z"],
        QUICK_TIMEOUT,
    )
    .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.split('\0')
        .find_map(|field| field.strip_prefix("worktree "))
        .map(str::to_string)
}
