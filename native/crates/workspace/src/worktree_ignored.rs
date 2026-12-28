//! Git-ignored files in a worktree: the ones a removal would delete without git's knowledge, and the ones a local-file copy may take.

use crate::leftovers::has_manifest;
use crate::worktree_git::{git, GIT_TIMEOUT};
use crate::worktree_include::{
    is_worktree_local_path, matches_worktree_include, parse_worktree_include, WORKTREE_SKIP_DIRS,
};
use crate::worktree_links::include_link_paths;
use std::fs;
use std::path::Path;

const MAX_IGNORED_FILES: usize = 20_000;
const MAX_CHECKED: usize = 2_000;
const MAX_COMPARED_BYTES: u64 = 16 * 1024 * 1024;
const TOO_MANY: &str = "too many to check";
const WORKTREE_INCLUDE: &str = ".worktreeinclude";

/// The include rules a main checkout declares, or none when it has no readable `.worktreeinclude`.
pub fn include_rules_of(repo: &Path) -> Vec<String> {
    let text = fs::read_to_string(repo.join(WORKTREE_INCLUDE)).unwrap_or_default();
    parse_worktree_include(&text)
}

/// Whether a link or junction stands on the way. Removing the worktree removes the link, never what it names.
fn link_on_the_way(root: &Path, path: &str) -> bool {
    let mut at = root.to_path_buf();
    path.trim_end_matches('/').split('/').any(|part| {
        at.push(part);
        fs::symlink_metadata(&at).is_ok_and(|info| info.file_type().is_symlink())
    })
}

/// Whether a folder on the way is build output: one with the manifest that can make it again.
fn in_build_output(tree: &Path, path: &str) -> bool {
    let folders = match path.strip_suffix('/') {
        Some(folder) => folder,
        None => path.rsplit_once('/').map_or("", |(folders, _)| folders),
    };
    let mut parent = tree.to_path_buf();
    folders.split('/').any(|part| {
        let found = has_manifest(&parent, &part.to_lowercase());
        parent.push(part);
        found
    })
}

fn would_be_lost(tree: &Path, path: &str) -> bool {
    !link_on_the_way(tree, path) && !in_build_output(tree, path)
}

/// The ignored files a removal would lose. None when git could not say.
fn ignored_entries(tree: &Path) -> Option<Vec<String>> {
    let mut files = Vec::new();
    for entry in list_collapsed(tree).ok()? {
        if !would_be_lost(tree, &entry) {
            continue;
        }
        let found = match entry.strip_suffix('/') {
            Some(folder) => list_inside(tree, folder).ok()?,
            None => vec![entry],
        };
        files.extend(found.into_iter().filter(|path| would_be_lost(tree, path)));
        if files.len() > MAX_CHECKED {
            return Some(vec![TOO_MANY.to_string()]);
        }
    }
    Some(files)
}

/// Whether the main checkout holds the very same file. A link there or a large file counts as different.
fn same_as_main(tree: &Path, repo: &Path, path: &str) -> bool {
    if link_on_the_way(repo, path) {
        return false;
    }
    let (here, there) = (tree.join(path), repo.join(path));
    let length = |file: &Path| {
        let info = fs::metadata(file).ok().filter(|info| info.is_file())?;
        Some(info.len()).filter(|length| *length <= MAX_COMPARED_BYTES)
    };
    match (length(&here), length(&there)) {
        (Some(ours), Some(theirs)) if ours == theirs => {
            matches!((fs::read(here), fs::read(there)), (Ok(ours), Ok(theirs)) if ours == theirs)
        }
        _ => false,
    }
}

fn split_nul(text: &str) -> Vec<String> {
    text.split('\0')
        .filter(|field| !field.is_empty())
        .map(str::to_string)
        .collect()
}

/// The ignored files a worktree removal would lose: all but build output, links and included files that are the same in
/// the main checkout. None when git could not say.
pub fn ignored_data(tree: &Path, repo: &Path) -> Option<Vec<String>> {
    let rules = include_rules_of(repo);
    let mut files = ignored_entries(tree)?;
    files
        .retain(|path| !(matches_worktree_include(path, &rules) && same_as_main(tree, repo, path)));
    Some(files)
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
