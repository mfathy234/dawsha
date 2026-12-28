//! Linked worktrees with the reason each is locked, and local branches that are fully merged into the main branch.

use super::{any_inside, id_of, InUse, LeftKind, Leftover, Note};
use crate::worktree_git::{git, is_full_sha, GIT_TIMEOUT};
use crate::worktree_health::{ignored_summary, is_safe, CleanupCandidate};
use crate::worktree_inspect::{default_bases, inspect_unsized, map_limited, InspectContext};
use crate::worktree_list::{linked_worktrees, parse_worktree_list, ListedWorktree};
use crate::worktree_paths::{drive_connected, same_folder};
use crate::worktree_plural::plural;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const INSPECT_AT_ONCE: usize = 4;
const MAX_TREES: usize = 200;
const MAX_BRANCHES: usize = 500;
/// Branches that stay even when everything on them is merged.
const LONG_LIVED: [&str; 8] = [
    "main",
    "master",
    "develop",
    "dev",
    "staging",
    "stage",
    "production",
    "release",
];

fn listed_trees(main: &str) -> Option<Vec<ListedWorktree>> {
    let listed = git(
        Path::new(main),
        &["worktree", "list", "--porcelain", "-z"],
        GIT_TIMEOUT,
    );
    listed.ok.then(|| parse_worktree_list(&listed.stdout))
}

/// The branches that have a stash of their own; None when git cannot say.
fn stashed(main: &str) -> Option<HashSet<String>> {
    let run = git(
        Path::new(main),
        &["stash", "list", "--format=%gs"],
        GIT_TIMEOUT,
    );
    run.ok.then(|| {
        run.stdout
            .lines()
            .filter_map(|line| {
                let rest = line
                    .strip_prefix("WIP on ")
                    .or_else(|| line.strip_prefix("On "))?;
                rest.split_once(':').map(|(branch, _)| branch.to_string())
            })
            .collect()
    })
}

fn lines_of(folder: &Path, args: &[&str]) -> Option<String> {
    let run = git(folder, args, GIT_TIMEOUT);
    (run.ok && !run.stdout.is_empty()).then_some(run.stdout)
}

/// When `sha` reached the main branch: the first merge after it, else its own commit.
fn merged_at(main: &Path, sha: &str, bases: &[String]) -> i64 {
    let merge = bases.iter().find_map(|base| {
        let range = format!("{sha}..{base}");
        lines_of(
            main,
            &["log", "--merges", "--ancestry-path", "--format=%ct", &range],
        )
    });
    merge
        .or_else(|| lines_of(main, &["log", "-1", "--format=%ct", sha]))
        .and_then(|text| text.lines().last()?.parse().ok())
        .unwrap_or(0)
}

/// Why a detached head must stay: its commits are on no branch and no remote. Asked of the main checkout, so it works
/// when the folder is gone.
fn detached_lock(main: &Path, head: &str) -> Option<String> {
    let args = [
        "rev-list",
        "--count",
        head,
        "--not",
        "--branches",
        "--remotes",
    ];
    let count = lines_of(main, &args).and_then(|text| text.parse::<usize>().ok());
    match count.filter(|_| is_full_sha(head)) {
        Some(0) => None,
        Some(count) => Some(format!(
            "{} not saved anywhere else",
            plural(count, "commit", "commits")
        )),
        None => Some("Could not be checked".to_string()),
    }
}

fn unsaved(candidate: &CleanupCandidate) -> Option<String> {
    let dirty = candidate.dirty_files;
    if dirty > 0 {
        return Some(format!(
            "{} not saved anywhere else",
            plural(dirty, "file", "files")
        ));
    }
    if candidate.ignored_files > 0 {
        return Some(format!(
            "Holds files git ignores: {}",
            ignored_summary(candidate)
        ));
    }
    (candidate.ahead > 0).then(|| {
        format!(
            "{} not saved anywhere else",
            plural(candidate.ahead, "commit", "commits")
        )
    })
}

fn tree_lock(
    candidate: &CleanupCandidate,
    stashes: Option<&HashSet<String>>,
    session: bool,
    sha: &str,
    main: &Path,
) -> Option<String> {
    if session {
        return Some("A session is open in it".into());
    }
    if candidate.locked {
        return Some("git has it locked".into());
    }
    if !drive_connected(Path::new(&candidate.path)) {
        return Some("Its drive is not connected".into());
    }
    if candidate.missing {
        return candidate
            .branch
            .is_empty()
            .then(|| detached_lock(main, sha))
            .flatten();
    }
    if candidate.hidden_edits {
        return Some("Has files Git is told to ignore changes in".into());
    }
    let unchecked = || Some("Could not be checked".to_string());
    if !candidate.status_known || !is_full_sha(sha) {
        return unchecked();
    }
    if let Some(reason) = unsaved(candidate) {
        return Some(reason);
    }
    let Some(stashes) = stashes else {
        return unchecked();
    };
    if stashes.contains(&candidate.branch) {
        return Some("A stash belongs to its branch".into());
    }
    if candidate.branch.is_empty() {
        return detached_lock(main, sha);
    }
    (!candidate.has_upstream && !candidate.merged).then(|| "Never pushed or merged".into())
}

/// Every linked worktree of the repository.
pub(super) fn worktrees(
    project: &str,
    main: &str,
    projects: &[String],
    in_use: &InUse,
) -> Vec<Leftover> {
    let Some(trees) = listed_trees(main) else {
        return Vec::new();
    };
    let context = InspectContext {
        main: main.to_string(),
        bases: default_bases(Path::new(main)),
        open_paths: Vec::new(),
        merged_heads: in_use.merged_heads.clone(),
    };
    let linked = linked_worktrees(&trees);
    let linked = &linked[..linked.len().min(MAX_TREES)];
    let stashes = stashed(main);
    let found = map_limited(linked, INSPECT_AT_ONCE, |tree| {
        (inspect_unsized(&context, tree), tree.head.clone())
    });
    found
        .into_iter()
        .filter(|(candidate, _)| !same_folder(&candidate.path, main))
        .map(|(candidate, sha)| {
            let folders = [in_use.sessions.as_slice(), in_use.runs.as_slice()].concat();
            let session = any_inside(&candidate.path, &folders);
            let lock = tree_lock(&candidate, stashes.as_ref(), session, &sha, Path::new(main));
            let added = projects.iter().any(|p| same_folder(p, &candidate.path));
            let note = if candidate.missing {
                Note::Gone
            } else if candidate.merged && lock.is_none() {
                Note::Merged(merged_at(Path::new(main), &sha, &context.bases))
            } else {
                Note::Pushed
            };
            let name = candidate
                .path
                .trim_end_matches(['\\', '/'])
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or(&candidate.path)
                .to_string();
            Leftover {
                id: id_of(LeftKind::Worktree, main, &candidate.path, &candidate.branch),
                kind: LeftKind::Worktree,
                project: project.to_string(),
                repo: main.to_string(),
                safe: lock.is_none() && !candidate.missing && is_safe(&candidate) && !added,
                path: candidate.path,
                name,
                branch: candidate.branch,
                sha,
                lock,
                note,
            }
        })
        .collect()
}

/// The main branches by name; empty when the repository has none that can be told apart.
fn main_branches(main: &Path) -> Vec<String> {
    default_bases(main)
        .into_iter()
        .filter(|base| base == "main" || base == "master" || base.starts_with("origin/"))
        .collect()
}

/// Local branches merged into a main branch, with their head and the main branch's name.
fn merged_branches(main: &Path, bases: &[String]) -> BTreeMap<String, (String, String)> {
    let mut found = BTreeMap::new();
    for base in bases {
        let merged = format!("--merged={base}");
        let format = "--format=%(objectname) %(refname)";
        let run = git(
            main,
            &["for-each-ref", format, &merged, "refs/heads/"],
            GIT_TIMEOUT,
        );
        if !run.ok {
            continue;
        }
        let into = base.strip_prefix("origin/").unwrap_or(base);
        for line in run.stdout.lines() {
            let Some((sha, name)) = line.split_once(" refs/heads/") else {
                continue;
            };
            found
                .entry(name.to_string())
                .or_insert_with(|| (sha.to_string(), into.to_string()));
        }
    }
    found
}

/// Finished branches: merged, not checked out anywhere, without a stash, and not a long-lived one.
pub(super) fn branches(project: &str, main: &str) -> Vec<Leftover> {
    let (Some(trees), Some(stashes)) = (listed_trees(main), stashed(main)) else {
        return Vec::new();
    };
    let folder = Path::new(main);
    let bases = main_branches(folder);
    merged_branches(folder, &bases)
        .into_iter()
        .filter(|(name, (sha, into))| {
            name != into
                && !LONG_LIVED.contains(&name.to_lowercase().as_str())
                && !bases
                    .iter()
                    .any(|base| base.strip_prefix("origin/") == Some(name))
                && !stashes.contains(name)
                && !trees.iter().any(|tree| tree.branch.as_ref() == Some(name))
                && is_full_sha(sha)
                && !name.starts_with('-')
        })
        .take(MAX_BRANCHES)
        .map(|(name, (sha, into))| Leftover {
            id: id_of(LeftKind::Branch, main, "", &name),
            kind: LeftKind::Branch,
            project: project.to_string(),
            repo: main.to_string(),
            path: String::new(),
            name: name.clone(),
            branch: name,
            sha,
            lock: None,
            note: Note::MergedInto(into),
            safe: true,
        })
        .collect()
}
