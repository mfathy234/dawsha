//! Git-ignored files in a worktree: the ones a removal would delete without git's knowledge, and the ones a local-file copy may take.

use crate::worktree_git::{git, GIT_TIMEOUT};
use crate::worktree_include::{
    is_worktree_local_path, matches_worktree_include, parse_worktree_include, WORKTREE_SKIP_DIRS,
};
use crate::worktree_links::include_link_paths;
use std::fs;
use std::path::Path;

const MAX_IGNORED_FILES: usize = 20_000;
const WORKTREE_INCLUDE: &str = ".worktreeinclude";

/// Ignored files worth keeping: everything but build and dependency folders and the copies `.worktreeinclude` made from the main checkout.
pub fn ignored_blockers(paths: &[String], include_rules: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter(|path| {
            let trimmed = path.trim_end_matches('/');
            !trimmed
                .split('/')
                .any(|part| WORKTREE_SKIP_DIRS.contains(&part.to_lowercase().as_str()))
                && !matches_worktree_include(path, include_rules)
        })
        .cloned()
        .collect()
}

/// The include rules a main checkout declares, or none when it has no readable `.worktreeinclude`.
pub fn include_rules_of(repo: &Path) -> Vec<String> {
    let text = fs::read_to_string(repo.join(WORKTREE_INCLUDE)).unwrap_or_default();
    parse_worktree_include(&text)
}

/// Lists the ignored entries git reports for a worktree, with collapsed folders expanded, minus the dependency folders.
fn ignored_entries(tree: &Path) -> Option<Vec<String>> {
    let listed = git(tree, &["status", "--porcelain", "--ignored"], GIT_TIMEOUT);
    if !listed.ok {
        return None;
    }
    let mut files = Vec::new();
    for entry in listed
        .stdout
        .lines()
        .filter_map(|line| line.strip_prefix("!! "))
        .map(str::trim)
    {
        if !entry.ends_with('/') {
            files.push(entry.to_string());
            continue;
        }
        let trimmed = entry.trim_end_matches('/');
        if trimmed
            .split('/')
            .any(|part| WORKTREE_SKIP_DIRS.contains(&part.to_lowercase().as_str()))
        {
            continue;
        }
        let inside = git(
            tree,
            &[
                "ls-files",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--",
                entry,
            ],
            GIT_TIMEOUT,
        );
        if inside.ok {
            files.extend(split_lines(&inside.stdout));
        } else {
            files.push(entry.to_string());
        }
    }
    Some(files)
}

fn split_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_string)
        .collect()
}

fn split_nul(text: &str) -> Vec<String> {
    text.split('\0')
        .filter(|field| !field.is_empty())
        .map(str::to_string)
        .collect()
}

/// The ignored files in a worktree that are not disposable, or None when git could not say.
pub fn ignored_data(tree: &Path, repo: &Path) -> Option<Vec<String>> {
    let files = ignored_entries(tree)?;
    Some(ignored_blockers(&files, &include_rules_of(repo)))
}

fn in_dependency_folder(path: &str) -> bool {
    path.split('/')
        .any(|part| WORKTREE_SKIP_DIRS.contains(&part.to_lowercase().as_str()))
}

/// Every ignored file of a checkout, as repository-relative paths, excluding dependency folders and links.
/// With `rules`, a link the rules select must resolve inside the checkout, or the scan fails.
pub fn ignored_files(root: &Path, rules: Option<&[String]>) -> Result<Vec<String>, String> {
    let links = include_link_paths(root)?;
    if let Some(rules) = rules {
        check_selected_links(root, &links, rules)?;
    }
    let mut files = Vec::new();
    for entry in list_collapsed(root)? {
        if !entry.ends_with('/') {
            files.push(entry);
            continue;
        }
        let trimmed = entry.trim_end_matches('/').to_string();
        if in_dependency_folder(&trimmed) || is_linked(&links, &trimmed) {
            continue;
        }
        files.extend(list_inside(root, &trimmed)?);
    }
    files.retain(|path| {
        !in_dependency_folder(path) && !is_linked(&links, path) && is_worktree_local_path(path)
    });
    if files.len() > MAX_IGNORED_FILES {
        return Err("There are too many ignored local files to scan safely. Narrow the project ignore rules.".to_string());
    }
    Ok(files)
}

fn scan_failed() -> String {
    "Could not list ignored local files. The scan may exceed its limit.".to_string()
}

/// Lists ignored entries with a folder that is wholly ignored shown once, with a trailing slash.
fn list_collapsed(root: &Path) -> Result<Vec<String>, String> {
    let listed = git(
        root,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ],
        GIT_TIMEOUT,
    );
    if !listed.ok {
        return Err(scan_failed());
    }
    Ok(split_nul(&listed.stdout))
}

/// Every ignored file inside one folder of the checkout.
fn list_inside(root: &Path, folder: &str) -> Result<Vec<String>, String> {
    let inside = git(
        root,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "-z",
            "--",
            folder,
        ],
        GIT_TIMEOUT,
    );
    if !inside.ok {
        return Err(scan_failed());
    }
    Ok(split_nul(&inside.stdout))
}

/// A link the include rules select must point inside the checkout; a link that leaves it stops the copy.
fn check_selected_links(root: &Path, links: &[String], rules: &[String]) -> Result<(), String> {
    for path in links {
        if !matches_worktree_include(path, rules)
            && !matches_worktree_include(&format!("{path}/__link__"), rules)
        {
            continue;
        }
        let resolved = dawsha_git::real_path(&root.join(path))
            .ok_or_else(|| format!("Cannot copy {path}: its link target is unavailable."))?;
        if !dawsha_git::inside_root(root, &resolved) {
            return Err(format!(
                "Cannot copy {path}: it points outside the main checkout."
            ));
        }
    }
    Ok(())
}

fn is_linked(links: &[String], path: &str) -> bool {
    links
        .iter()
        .any(|link| path == link || path.starts_with(&format!("{link}/")))
}
