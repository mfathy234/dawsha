//! Repositories that a project's sessions also edited, offered only when a configured project accepts them.

use crate::known::{known_project_folder, ProjectFolder};
use crate::paths::{comparable, dedupe_roots, folder_name, is_absolute_path, normal};
use crate::repo::repo_root;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

const MAX_CANDIDATE_FOLDERS: usize = 40;
const MAX_LINKED_REPOS: usize = 8;
const MAX_EXTERNAL_FOLDERS: usize = 40;

/// A repository a session touched. `project_id` is the configured project that accepts it, or None when Dawsha does not know it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedRepo {
    pub folder: String,
    pub name: String,
    pub project_id: Option<String>,
}

fn root_of(path: &str) -> Option<String> {
    let location = Path::new(path);
    let info = fs::metadata(location).ok()?;
    let folder = if info.is_dir() {
        location.to_path_buf()
    } else {
        location
            .parent()
            .map_or_else(|| location.to_path_buf(), Path::to_path_buf)
    };
    let folder = folder.to_string_lossy().into_owned();
    Some(repo_root(&folder).unwrap_or(folder))
}

/// Repositories for the folders a session touched (absolute paths only, at most 40), deduplicated and at most 8. A repository
/// accepted by the project `project_id` itself is left out. Nothing is added to the project list.
pub fn linked_repos(
    projects: &[ProjectFolder],
    project_id: &str,
    folders: &[String],
) -> Vec<LinkedRepo> {
    let candidates = folders
        .iter()
        .filter(|folder| is_absolute_path(folder) && !folder.contains('\0'))
        .take(MAX_CANDIDATE_FOLDERS);
    let roots: Vec<String> = candidates.filter_map(|folder| root_of(folder)).collect();
    let mut linked = Vec::new();
    for root in dedupe_roots(&roots) {
        let accepted = projects
            .iter()
            .find(|project| known_project_folder(std::slice::from_ref(project), &root).is_some())
            .map(|project| project.id.clone());
        if accepted.as_deref() == Some(project_id) {
            continue;
        }
        linked.push(LinkedRepo {
            name: folder_name(&root),
            folder: root,
            project_id: accepted,
        });
        if linked.len() >= MAX_LINKED_REPOS {
            break;
        }
    }
    linked
}

fn is_inside(root: &str, path: &str) -> bool {
    let (root, path) = (comparable(root), comparable(path));
    path == root || path.starts_with(&format!("{root}/"))
}

fn parent_of(path: &str) -> String {
    let clean = normal(path);
    match clean.rfind('/') {
        Some(cut) if cut > 0 => clean[..cut].to_string(),
        _ => clean,
    }
}

/// The folders that absolute file paths sit in when they are outside the project and its checkouts, most touched first.
pub fn external_folders(
    paths: &[String],
    project_folder: &str,
    checkouts: &[String],
) -> Vec<String> {
    let own: Vec<&str> = std::iter::once(project_folder)
        .chain(checkouts.iter().map(String::as_str))
        .collect();
    let mut counts: HashMap<String, (String, usize)> = HashMap::new();
    for path in paths {
        if !is_absolute_path(path) || own.iter().any(|root| is_inside(root, path)) {
            continue;
        }
        let folder = parent_of(path);
        counts
            .entry(comparable(&folder))
            .and_modify(|entry| entry.1 += 1)
            .or_insert((folder, 1));
    }
    let mut entries: Vec<(String, usize)> = counts.into_values().collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    entries
        .into_iter()
        .take(MAX_EXTERNAL_FOLDERS)
        .map(|entry| entry.0)
        .collect()
}
