//! Unlinking a worktree's links before an unforced removal: only once git is going to accept it, and never a link git
//! tracks, so a refused removal leaves the worktree as it was.

use crate::worktree_git::{git, GIT_TIMEOUT};
use crate::worktree_links::{detach_links, scan_links, unlink_all};
use crate::worktree_list::parse_worktree_list;
use crate::worktree_paths::same_folder;
use std::path::{Path, PathBuf};

/// The index modes of a symbolic link and of a submodule.
const LINK_MODE: &str = "120000";
const SUBMODULE_MODE: &str = "160000";

/// The tracked paths with their index mode; None when git could not say.
fn index_entries(tree: &Path) -> Option<Vec<(String, String)>> {
    let run = git(tree, &["ls-files", "-s", "-z"], GIT_TIMEOUT);
    run.ok.then(|| {
        run.stdout
            .split('\0')
            .filter_map(|entry| {
                let (facts, path) = entry.split_once('\t')?;
                let mode = facts.split(' ').next()?;
                Some((mode.to_string(), path.to_string()))
            })
            .collect()
    })
}

/// A link's path as git writes it.
fn in_tree(tree: &Path, link: &Path) -> String {
    link.strip_prefix(tree)
        .unwrap_or(link)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Whether git would remove the worktree once the loose links are gone: nothing changed or new but those links.
fn clean_but_for(tree: &Path, loose: &[String]) -> bool {
    let args = [
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=all",
        "--ignore-submodules=none",
    ];
    let status = git(tree, &args, GIT_TIMEOUT);
    let is_loose = |entry: &str| {
        entry.strip_prefix("?? ").is_some_and(|path| {
            let path = path.trim_end_matches('/');
            loose.iter().any(|link| {
                path.strip_prefix(link.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
        })
    };
    status.ok
        && status
            .stdout
            .split('\0')
            .filter(|entry| !entry.is_empty())
            .all(is_loose)
}

/// Why a folder stays.
fn kept(tree: &Path, why: &str) -> Option<String> {
    Some(format!("{} {why}, so it was kept.", tree.display()))
}

/// Unlinks the links git does not track, after making sure it would accept the removal.
fn detach_loose(tree: &Path, links: Vec<PathBuf>) -> Option<String> {
    let Some(index) = index_entries(tree) else {
        return kept(tree, "could not be checked");
    };
    let populated = |(mode, path): &(String, String)| {
        mode == SUBMODULE_MODE && tree.join(path).join(".git").exists()
    };
    if index.iter().any(populated) {
        return kept(tree, "holds a submodule");
    }
    let tracked = |link: &PathBuf| {
        let path = in_tree(tree, link);
        index
            .iter()
            .any(|(mode, held)| mode == LINK_MODE && *held == path)
    };
    let loose: Vec<PathBuf> = links.into_iter().filter(|link| !tracked(link)).collect();
    let names: Vec<String> = loose.iter().map(|link| in_tree(tree, link)).collect();
    if !clean_but_for(tree, &names) {
        return kept(tree, "has modified or untracked files");
    }
    if unlink_all(&loose).is_some() {
        return kept(tree, "has a link that could not be removed");
    }
    let left = scan_links(tree);
    if left.too_large || !left.links.iter().all(tracked) {
        return kept(tree, "still has a link");
    }
    None
}

/// Makes a worktree's links safe for `git worktree remove`. Returns why the folder is left alone, or None.
pub(crate) fn detach_before_remove(repo: &Path, tree: &Path) -> Option<String> {
    let listed = git(
        repo,
        &["worktree", "list", "--porcelain", "-z"],
        GIT_TIMEOUT,
    );
    if !listed.ok {
        return kept(tree, "could not be checked");
    }
    let wanted = tree.to_string_lossy();
    let entry = parse_worktree_list(&listed.stdout)
        .into_iter()
        .find(|entry| same_folder(&entry.path, &wanted));
    // A folder git no longer knows is deleted whole afterwards, so every link goes first.
    let Some(entry) = entry else {
        return detach_links(tree);
    };
    if entry.locked {
        return kept(tree, "is locked by git");
    }
    let scan = scan_links(tree);
    if scan.too_large {
        return kept(tree, "is too large to check for links");
    }
    // Without links there is nothing to damage, and git does its own checking.
    if scan.links.is_empty() {
        return None;
    }
    detach_loose(tree, scan.links)
}
