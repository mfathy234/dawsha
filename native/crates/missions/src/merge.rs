//! Diff review and merge-back: shows a finished task's changes, and merges its checkpoint into the project's current branch when it is safe.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::git::{git_text, is_oid, GitError};
use crate::paths::is_absolute;
use crate::provider::worker_environment;

pub const DIFF_FILE_CHARS: usize = 20_000;
pub const DIFF_TOTAL_CHARS: usize = 200_000;
pub const DIFF_MAX_FILES: usize = 100;
const GIT_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// What the merge needs to know about one task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRefs {
    pub repo: PathBuf,
    pub base: String,
    pub checkpoint: String,
    pub branch: String,
    pub task_id: String,
}

/// One changed file in a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffFile {
    pub path: String,
    pub status: String,
    pub patch: String,
}

/// The changes a task made against its mission base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDiff {
    pub branch: String,
    pub target: String,
    pub base: String,
    pub checkpoint: String,
    pub stat: String,
    pub files: Vec<DiffFile>,
    pub truncated: bool,
}

/// The result of a merge: the branch, the branch it went into, and the resulting commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskMerge {
    pub branch: String,
    pub target: String,
    pub commit: String,
}

fn env() -> Vec<(String, String)> {
    worker_environment(&|name| std::env::var(name).ok(), "")
}

fn check(refs: &TaskRefs) -> Result<(), String> {
    let branch_ok = refs.branch.strip_prefix("mission/").is_some_and(|rest| {
        rest.split_once('/').is_some_and(|(mission, task)| {
            short_id(mission)
                && task
                    .rsplit_once('-')
                    .is_some_and(|(a, b)| short_id(a) && short_id(b))
        })
    });
    if !is_absolute(&refs.repo.to_string_lossy())
        || !is_oid(&refs.base)
        || !is_oid(&refs.checkpoint)
        || !branch_ok
        || !short_id(&refs.task_id)
    {
        return Err("This task has no branch to inspect.".into());
    }
    Ok(())
}

fn short_id(text: &str) -> bool {
    (1..=64).contains(&text.len()) && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn verify_branch(refs: &TaskRefs) -> Result<(), String> {
    let spec = format!("refs/heads/{}^{{commit}}", refs.branch);
    let head = git_text(
        &refs.repo,
        &["rev-parse", "--verify", "--quiet", &spec],
        &env(),
        GIT_WAIT,
    )
    .map_err(|_| format!("Branch {} no longer exists in the project.", refs.branch))?;
    if head.trim() != refs.checkpoint {
        return Err(format!(
            "Branch {} moved since the reviewed checkpoint. Nothing was merged.",
            refs.branch
        ));
    }
    Ok(())
}

fn status_word(code: &str) -> String {
    match code.chars().next() {
        Some('A') => "added".into(),
        Some('M') => "modified".into(),
        Some('D') => "deleted".into(),
        Some('T') => "type changed".into(),
        _ => code.to_string(),
    }
}

fn truncate(text: String, max: usize) -> (String, bool) {
    if text.chars().count() > max {
        (
            format!(
                "{}\n[diff truncated]",
                text.chars().take(max).collect::<String>()
            ),
            true,
        )
    } else {
        (text, false)
    }
}

/// Changes between the mission's base commit and the task checkpoint, with bounded per-file patches.
pub fn diff_task(refs: &TaskRefs) -> Result<TaskDiff, String> {
    check(refs)?;
    verify_branch(refs)?;
    let env = env();
    let range = [refs.base.as_str(), refs.checkpoint.as_str()];
    let common = [
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
    ];
    let run =
        |args: &[&str]| git_text(&refs.repo, args, &env, GIT_WAIT).map_err(|e: GitError| e.message);
    let stat = run(&[&common[..], &["--stat=100"], &range].concat())?
        .trim()
        .to_string();
    let rows_text = run(&[&common[..], &["--name-status", "-z"], &range].concat())?;
    let rows: Vec<&str> = rows_text.split('\0').filter(|r| !r.is_empty()).collect();
    let mut truncated = rows.len() > DIFF_MAX_FILES * 2;
    let mut files = Vec::new();
    let mut used = 0;
    for pair in rows.chunks(2).take(DIFF_MAX_FILES) {
        let [code, path] = pair else { break };
        let mut patch = String::new();
        if used < DIFF_TOTAL_CHARS {
            let raw = run(&[&common[..], &["--unified=3"], &range, &["--", path]].concat())?;
            let (clipped, cut) = truncate(raw, DIFF_FILE_CHARS);
            truncated |= cut;
            used += clipped.chars().count();
            patch = clipped;
        } else {
            truncated = true;
        }
        files.push(DiffFile {
            path: path.to_string(),
            status: status_word(code),
            patch,
        });
    }
    let current = run(&["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap_or_default()
        .trim()
        .to_string();
    let target = if current == "HEAD" {
        String::new()
    } else {
        current
    };
    Ok(TaskDiff {
        branch: refs.branch.clone(),
        target,
        base: refs.base.clone(),
        checkpoint: refs.checkpoint.clone(),
        stat,
        files,
        truncated,
    })
}

static MERGES: Mutex<()> = Mutex::new(());

/// Merges run one at a time so two requests can never interleave inside one working tree.
pub fn merge_task(refs: &TaskRefs) -> Result<TaskMerge, String> {
    let _guard = MERGES.lock().unwrap_or_else(|e| e.into_inner());
    merge_now(refs)
}

fn identity(repo: &Path) -> Vec<(String, String)> {
    let read = |key: &str| {
        git_text(repo, &["config", "--get", key], &env(), GIT_WAIT)
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };
    let (name, email) = (read("user.name"), read("user.email"));
    if !name.is_empty() && !email.is_empty() {
        return vec![];
    }
    let name = if name.is_empty() {
        "Dawsha Missions".to_string()
    } else {
        name
    };
    let email = if email.is_empty() {
        "missions@localhost".to_string()
    } else {
        email
    };
    vec![
        ("GIT_AUTHOR_NAME".into(), name.clone()),
        ("GIT_COMMITTER_NAME".into(), name),
        ("GIT_AUTHOR_EMAIL".into(), email.clone()),
        ("GIT_COMMITTER_EMAIL".into(), email),
    ]
}

fn merge_now(refs: &TaskRefs) -> Result<TaskMerge, String> {
    check(refs)?;
    verify_branch(refs)?;
    let repo = &refs.repo;
    let env = env();
    let target = git_text(repo, &["rev-parse", "--abbrev-ref", "HEAD"], &env, GIT_WAIT)
        .map_err(|e| e.message)?
        .trim()
        .to_string();
    if target.is_empty() || target == "HEAD" {
        return Err(
            "The project is not on a branch. Check out the branch to merge into, then try again."
                .into(),
        );
    }
    if has_merge_head(repo, &env) {
        return Err("Finish or abort the merge already in progress in this project first.".into());
    }
    let head = |args: &[&str]| {
        git_text(repo, args, &env, GIT_WAIT)
            .map(|v| v.trim().to_string())
            .map_err(|e| e.message)
    };
    if git_text(
        repo,
        &["merge-base", "--is-ancestor", &refs.checkpoint, "HEAD"],
        &env,
        GIT_WAIT,
    )
    .is_ok()
    {
        return Ok(TaskMerge {
            branch: refs.branch.clone(),
            target,
            commit: head(&["rev-parse", "HEAD"])?,
        });
    }
    ensure_clean(refs, &env)?;
    let message = format!("merge: mission task {} from {}", refs.task_id, refs.branch);
    let mut merge_env = env.clone();
    merge_env.extend(identity(repo));
    if let Err(error) = git_text(
        repo,
        &[
            "merge",
            "--no-ff",
            "--no-edit",
            "-m",
            &message,
            &refs.checkpoint,
        ],
        &merge_env,
        GIT_WAIT,
    ) {
        return Err(merge_failure(refs, &target, &error, &env));
    }
    Ok(TaskMerge {
        branch: refs.branch.clone(),
        target,
        commit: head(&["rev-parse", "HEAD"])?,
    })
}

fn has_merge_head(repo: &Path, env: &[(String, String)]) -> bool {
    git_text(
        repo,
        &["rev-parse", "-q", "--verify", "MERGE_HEAD"],
        env,
        GIT_WAIT,
    )
    .is_ok()
}

fn ensure_clean(refs: &TaskRefs, env: &[(String, String)]) -> Result<(), String> {
    let repo = &refs.repo;
    let touched_text = git_text(
        repo,
        &[
            "diff",
            "--name-only",
            "--no-renames",
            "-z",
            &refs.base,
            &refs.checkpoint,
        ],
        env,
        GIT_WAIT,
    )
    .map_err(|e| e.message)?;
    let touched: Vec<&str> = touched_text.split('\0').filter(|s| !s.is_empty()).collect();
    let mut status_args = vec!["status", "--porcelain", "-z", "--untracked-files=all", "--"];
    status_args.extend(touched);
    let dirty_text = git_text(repo, &status_args, env, GIT_WAIT).map_err(|e| e.message)?;
    let staged_text = git_text(
        repo,
        &["diff", "--cached", "--name-only", "-z"],
        env,
        GIT_WAIT,
    )
    .map_err(|e| e.message)?;
    let dirty: Vec<String> = dirty_text
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(|row| row.chars().skip(3).collect())
        .collect();
    let staged: Vec<String> = staged_text
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if dirty.is_empty() && staged.is_empty() {
        return Ok(());
    }
    let mut names: Vec<String> = Vec::new();
    for name in dirty.into_iter().chain(staged) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let listed = names.into_iter().take(5).collect::<Vec<_>>().join(", ");
    Err(format!("Uncommitted changes in the project ({listed}). Commit or stash them, then merge. Nothing was changed."))
}

fn merge_failure(
    refs: &TaskRefs,
    target: &str,
    error: &GitError,
    env: &[(String, String)],
) -> String {
    let repo = &refs.repo;
    let conflicts: Vec<String> = git_text(
        repo,
        &["diff", "--name-only", "--diff-filter=U", "-z"],
        env,
        GIT_WAIT,
    )
    .map(|v| {
        v.split('\0')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default();
    let started = has_merge_head(repo, env);
    let aborted = started && git_text(repo, &["merge", "--abort"], env, GIT_WAIT).is_ok();
    let why = if conflicts.is_empty() {
        if error.message.is_empty() {
            "Git refused the merge.".to_string()
        } else {
            error.message.clone()
        }
    } else {
        format!(
            "Conflicts in {}.",
            conflicts
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let tail = if aborted {
        " The merge was aborted and your project is unchanged."
    } else if started {
        " Run \"git merge --abort\" in the project to restore it."
    } else {
        " The merge did not start and your project is unchanged."
    };
    format!("Could not merge {} into {target}. {why}{tail}", refs.branch)
}
