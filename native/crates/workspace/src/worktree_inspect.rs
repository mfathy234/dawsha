//! What git says about each linked worktree: whether its work is merged, what is unpushed or uncommitted, and how big it is.

use crate::folder_size::folder_size;
use crate::worktree_git::{git, is_full_sha, FETCH_TIMEOUT, GIT_TIMEOUT};
use crate::worktree_health::CleanupCandidate;
use crate::worktree_ignored::ignored_data;
use crate::worktree_list::ListedWorktree;
use crate::worktree_paths::{drive_connected, on_this_pc, same_folder};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

const MAX_NAMES: usize = 3;

/// The project-wide facts a row's check needs: its main checkout, the branches "merged" is measured against, open
/// sessions and the merged pull request heads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectContext {
    pub main: String,
    pub bases: Vec<String>,
    pub open_paths: Vec<String>,
    /// Branch to head commit of pull requests known to be merged.
    pub merged_heads: HashMap<String, String>,
}

fn ref_exists(main: &Path, reference: &str) -> bool {
    git(
        main,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("{reference}^{{commit}}"),
        ],
        GIT_TIMEOUT,
    )
    .ok
}

/// The branches "merged" is measured against: origin's default branch and its local twin, else main or master, else what the main checkout has open.
pub fn default_bases(main: &Path) -> Vec<String> {
    let head = git(
        main,
        &["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"],
        GIT_TIMEOUT,
    );
    let mut names: Vec<String> = Vec::new();
    if head.ok && !head.stdout.is_empty() {
        names.push(head.stdout.clone());
        names.push(
            head.stdout
                .strip_prefix("origin/")
                .unwrap_or(&head.stdout)
                .to_string(),
        );
    }
    names.extend(["main".to_string(), "master".to_string()]);
    let mut found: Vec<String> = Vec::new();
    for name in names {
        if !found.contains(&name) && ref_exists(main, &name) {
            found.push(name);
        }
    }
    if !found.is_empty() {
        return found;
    }
    let current = git(main, &["rev-parse", "--abbrev-ref", "HEAD"], GIT_TIMEOUT);
    if current.ok && !current.stdout.is_empty() && current.stdout != "HEAD" {
        return vec![current.stdout];
    }
    let sha = git(main, &["rev-parse", "HEAD"], GIT_TIMEOUT);
    if sha.ok && !sha.stdout.is_empty() {
        vec![sha.stdout]
    } else {
        Vec::new()
    }
}

/// Fetches and prunes deleted remote branches. Only called when the user asks. Returns an error text, or None.
pub fn refresh_remotes(main: &Path) -> Option<String> {
    let run = git(main, &["fetch", "--prune", "--quiet"], FETCH_TIMEOUT);
    (!run.ok).then(|| run.error_or("git could not fetch."))
}

fn contained(cwd: &Path, reference: &str, bases: &[String]) -> bool {
    bases.iter().any(|base| {
        git(
            cwd,
            &["merge-base", "--is-ancestor", reference, base],
            GIT_TIMEOUT,
        )
        .ok
    })
}

/// A squash or rebase merge leaves no ancestor, but every commit has an equal patch in the base: `git cherry` then lists no `+` line.
fn patches_in_base(cwd: &Path, reference: &str, bases: &[String]) -> bool {
    bases.iter().any(|base| {
        let run = git(cwd, &["cherry", base, reference], GIT_TIMEOUT);
        run.ok && !run.stdout.is_empty() && !run.stdout.lines().any(|line| line.starts_with('+'))
    })
}

fn merged_on_github(cwd: &Path, sha: Option<&str>) -> bool {
    match sha {
        Some(sha) if is_full_sha(sha) => {
            git(
                cwd,
                &["merge-base", "--is-ancestor", "HEAD", sha],
                GIT_TIMEOUT,
            )
            .ok
        }
        _ => false,
    }
}

fn upstream_of(main: &Path, branch: &str) -> bool {
    let run = git(
        main,
        &[
            "for-each-ref",
            "--format=%(upstream:short)|%(upstream:track)",
            &format!("refs/heads/{branch}"),
        ],
        GIT_TIMEOUT,
    );
    let mut fields = run.stdout.split('|');
    let name = fields.next().unwrap_or("");
    let track = fields.next().unwrap_or("");
    run.ok && !name.is_empty() && track != "[gone]"
}

fn count_lines(text: &str) -> usize {
    text.lines().filter(|line| !line.trim().is_empty()).count()
}

fn created_at_millis(path: &Path) -> i64 {
    let Ok(info) = fs::metadata(path) else {
        return now_millis();
    };
    info.created()
        .or_else(|_| info.modified())
        .map_or_else(|_| now_millis(), to_millis)
}

/// The current time in milliseconds since the Unix epoch.
pub fn now_millis() -> i64 {
    to_millis(SystemTime::now())
}

fn to_millis(time: SystemTime) -> i64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|span| i64::try_from(span.as_millis()).ok())
        .unwrap_or(0)
}

/// The git facts of one worktree that decide whether it is safe to remove.
struct GitFacts {
    merged: bool,
    dirty_files: usize,
    ignored_files: usize,
    ignored_names: Vec<String>,
    ahead: usize,
    hidden_edits: bool,
    status_known: bool,
}

/// Whether git was told to overlook a file whose edits would then not show in its status: a lowercase tag
/// (assume-unchanged), or `S` (skip-worktree) with the file there. A sparse checkout's absent files do not count.
/// None when git could not say.
fn hidden_edits(tree: &Path) -> Option<bool> {
    let run = git(tree, &["ls-files", "-v", "-z"], GIT_TIMEOUT);
    run.ok.then(|| {
        run.stdout
            .split('\0')
            .filter_map(|entry| entry.split_once(' '))
            .any(|(tag, file)| {
                tag.starts_with(|letter: char| letter.is_ascii_lowercase())
                    || (tag == "S" && fs::symlink_metadata(tree.join(file)).is_ok())
            })
    })
}

fn read_facts(context: &InspectContext, tree: &ListedWorktree, branch: &str) -> GitFacts {
    let path = Path::new(&tree.path);
    let main = Path::new(&context.main);
    let status = git(
        path,
        &["status", "--porcelain", "--untracked-files=all"],
        GIT_TIMEOUT,
    );
    let mut rev_args = vec!["rev-list", "--count", "HEAD", "--not", "--remotes"];
    rev_args.extend(context.bases.iter().map(String::as_str));
    let ahead_run = git(path, &rev_args, GIT_TIMEOUT);
    let ignored = ignored_data(path, main);
    let hidden = hidden_edits(path);
    let known = status.ok && ahead_run.ok && ignored.is_some();
    let counted = if known {
        ahead_run.stdout.parse::<usize>().ok()
    } else {
        Some(0)
    };
    let on_github = merged_on_github(path, context.merged_heads.get(branch).map(String::as_str));
    let merged = on_github
        || contained(path, "HEAD", &context.bases)
        || patches_in_base(path, "HEAD", &context.bases);
    let ignored = ignored.unwrap_or_default();
    GitFacts {
        merged,
        dirty_files: if status.ok {
            count_lines(&status.stdout)
        } else {
            0
        },
        ignored_files: ignored.len(),
        ignored_names: ignored.iter().take(MAX_NAMES).cloned().collect(),
        ahead: if merged { 0 } else { counted.unwrap_or(0) },
        hidden_edits: hidden == Some(true),
        status_known: known && counted.is_some() && hidden == Some(false),
    }
}

/// Everything the cleanup view and the removal check need to know about one linked worktree.
pub fn inspect_worktree(context: &InspectContext, tree: &ListedWorktree) -> CleanupCandidate {
    let found = inspect_unsized(context, tree);
    if found.missing || !on_this_pc(Path::new(&tree.path)) {
        return found;
    }
    let size = folder_size(Path::new(&tree.path));
    CleanupCandidate {
        size_bytes: size.bytes,
        size_capped: size.capped,
        ..found
    }
}

/// [`inspect_worktree`] without counting the folder's size.
pub(crate) fn inspect_unsized(context: &InspectContext, tree: &ListedWorktree) -> CleanupCandidate {
    let branch = tree.branch.clone().unwrap_or_default();
    let path = Path::new(&tree.path);
    // An unplugged drive is not a gone folder: it cannot be checked, as with a network share.
    let local = on_this_pc(path) && drive_connected(path);
    let missing = local && !path.exists();
    let in_use = context
        .open_paths
        .iter()
        .any(|open| same_folder(open, &tree.path));
    let has_upstream = !branch.is_empty() && upstream_of(Path::new(&context.main), &branch);
    if missing || !local {
        return CleanupCandidate {
            path: tree.path.clone(),
            branch,
            merged: false,
            size_bytes: 0,
            size_capped: false,
            created_at: now_millis(),
            dirty_files: 0,
            ignored_files: 0,
            ignored_names: Vec::new(),
            hidden_edits: false,
            status_known: local,
            locked: tree.locked,
            missing,
            ahead: 0,
            has_upstream,
            in_use,
        };
    }
    let facts = read_facts(context, tree, &branch);
    CleanupCandidate {
        path: tree.path.clone(),
        branch,
        merged: facts.merged,
        size_bytes: 0,
        size_capped: false,
        created_at: created_at_millis(path),
        dirty_files: facts.dirty_files,
        ignored_files: facts.ignored_files,
        ignored_names: facts.ignored_names,
        hidden_edits: facts.hidden_edits,
        status_known: facts.status_known,
        locked: tree.locked,
        missing,
        ahead: facts.ahead,
        has_upstream,
        in_use,
    }
}

/// Runs a per-item job in batches of `limit`, so a project with many worktrees does not start hundreds of git processes at once.
pub fn map_limited<T: Sync, R: Send>(
    items: &[T],
    limit: usize,
    run: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let mut results = Vec::with_capacity(items.len());
    for batch in items.chunks(limit.max(1)) {
        let done: Vec<R> = std::thread::scope(|scope| {
            let handles: Vec<_> = batch.iter().map(|item| scope.spawn(|| run(item))).collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
                })
                .collect()
        });
        results.extend(done);
    }
    results
}
