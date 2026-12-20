//! Git work inside a task's isolated worktree: base preparation, file snapshots, scope checks, commits and the edits a worker returns.

use std::path::Path;

use serde_json::{json, Value};

use crate::dispatch::Outcome;
use crate::git::{git_bytes, GitError, GIT_TIMEOUT};
use crate::limits::js_len;
use crate::planning::screen_text;
use crate::runner::{RunFail, RunResult};

const CHECK_CHARS: usize = 100_000;
const PREPARE_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// A file as the worker sees it: its content at the parent commit, or absent when the task creates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub path: String,
    pub content: Option<String>,
    pub mode: String,
}

impl Snapshot {
    pub fn to_json(&self) -> Value {
        json!({ "path": self.path, "content": self.content, "mode": self.mode })
    }
}

/// Git's sentence for any failed command inside a task: the worker never sees git's own output.
fn wrap(_: GitError) -> RunFail {
    RunFail::Run(
        "Git could not prepare or verify the isolated task. Check for dependency conflicts.".into(),
    )
}

/// Runs git with the mission identity, returns stdout decoded as UTF-8.
pub(crate) fn git(
    cwd: &Path,
    args: &[&str],
    env: &[(String, String)],
    input: Option<&[u8]>,
) -> Result<String, RunFail> {
    let bytes = git_bytes(cwd, args, env, input, GIT_TIMEOUT.min(PREPARE_WAIT)).map_err(wrap)?;
    String::from_utf8(bytes).map_err(|_| RunFail::Run("Use UTF-8 text files.".into()))
}

/// Writes the index's tree and commits it on top of the parents with the mission identity.
pub(crate) fn commit(
    cwd: &Path,
    env: &[(String, String)],
    parents: &[String],
    message: &str,
) -> Result<String, RunFail> {
    let tree = git(cwd, &["write-tree"], env, None)?.trim().to_string();
    let mut args: Vec<&str> = vec!["commit-tree", &tree];
    for parent in parents {
        args.push("-p");
        args.push(parent);
    }
    args.push("-m");
    args.push(message);
    Ok(git(cwd, &args, env, None)?.trim().to_string())
}

/// Rejects text that looks like credentials or is too large for a worker to read.
pub(crate) fn check_text(value: &str) -> Result<(), RunFail> {
    if !value.trim().is_empty() && screen_text(value).is_err() {
        return Err(RunFail::Run(
            "A file contains potential credentials, unsafe text or too much content.".into(),
        ));
    }
    if js_len(value) > CHECK_CHARS || value.contains('\0') {
        return Err(RunFail::Run("Choose smaller plain text files.".into()));
    }
    Ok(())
}

/// Puts the worktree at the checkpoint, or at the base with every prerequisite merged in. Returns the parent commit.
pub(crate) fn prepare(
    cwd: &Path,
    env: &[(String, String)],
    base: &str,
    checkpoint: Option<&str>,
    dependencies: &[String],
    cancelled: &dyn Fn() -> bool,
) -> Result<String, RunFail> {
    let mut parent = checkpoint.unwrap_or(base).to_string();
    git(cwd, &["read-tree", &parent], env, None)?;
    if checkpoint.is_some() {
        return Ok(parent);
    }
    let mut seen: Vec<&String> = Vec::new();
    for dep in dependencies {
        if seen.contains(&dep) {
            continue;
        }
        seen.push(dep);
        if cancelled() {
            return Err(RunFail::Aborted);
        }
        let common = git(cwd, &["merge-base", &parent, dep], env, None)?
            .trim()
            .to_string();
        if common == *dep {
            continue;
        }
        if common == parent {
            parent = dep.clone();
            git(cwd, &["read-tree", &parent], env, None)?;
        } else {
            git(
                cwd,
                &["read-tree", "-i", "-m", &common, &parent, dep],
                env,
                None,
            )?;
            parent = commit(
                cwd,
                env,
                &[parent.clone(), dep.clone()],
                "chore: combine mission prerequisites",
            )?;
        }
    }
    Ok(parent)
}

/// Reads each listed path at a commit. Directories and links are refused; a path the commit lacks is a new file.
pub(crate) fn snapshot(
    cwd: &Path,
    env: &[(String, String)],
    sha: &str,
    paths: &[String],
) -> Result<Vec<Snapshot>, RunFail> {
    let mut args: Vec<&str> = vec!["ls-tree", "-z", sha, "--"];
    args.extend(paths.iter().map(String::as_str));
    let tree = git(cwd, &args, env, None)?;
    let entries: Vec<(String, Vec<String>)> = tree
        .split('\0')
        .filter(|row| !row.is_empty())
        .filter_map(|row| row.split_once('\t'))
        .map(|(meta, path)| {
            (
                path.to_string(),
                meta.split(' ').map(str::to_string).collect(),
            )
        })
        .collect();
    let mut files = Vec::new();
    for path in paths {
        let Some((_, entry)) = entries.iter().find(|(p, _)| p == path) else {
            files.push(Snapshot {
                path: path.clone(),
                content: None,
                mode: "100644".into(),
            });
            continue;
        };
        let (mode, kind, id) = (entry.first(), entry.get(1), entry.get(2));
        let regular = matches!(mode.map(String::as_str), Some("100644") | Some("100755"));
        let (Some(mode), Some(kind), Some(id)) = (mode, kind, id) else {
            return Err(RunFail::Run(
                "Choose regular files, not directories or links.".into(),
            ));
        };
        if !regular || kind != "blob" || !crate::git::is_oid(id) {
            return Err(RunFail::Run(
                "Choose regular files, not directories or links.".into(),
            ));
        }
        let content = git(cwd, &["cat-file", "blob", id], env, None)?;
        check_text(&content)?;
        files.push(Snapshot {
            path: path.clone(),
            content: Some(content),
            mode: mode.clone(),
        });
    }
    let total: usize = files
        .iter()
        .map(|f| f.content.as_deref().map_or(0, js_len))
        .sum();
    if total > CHECK_CHARS {
        return Err(RunFail::Run("Split this task into smaller inputs.".into()));
    }
    Ok(files)
}

/// Changed files between two commits must be listed paths, and must pass git's whitespace check.
pub(crate) fn verify_scope(
    cwd: &Path,
    env: &[(String, String)],
    parent: &str,
    sha: &str,
    paths: &[String],
) -> Result<(), RunFail> {
    let changed = git(
        cwd,
        &[
            "diff-tree",
            "--no-commit-id",
            "--no-renames",
            "--name-only",
            "-r",
            "-z",
            parent,
            sha,
        ],
        env,
        None,
    )?;
    let names: Vec<&str> = changed.split('\0').filter(|s| !s.is_empty()).collect();
    if names.is_empty() || names.iter().any(|n| !paths.iter().any(|p| p == n)) {
        return Err(RunFail::Run("Missing or out-of-scope changes.".into()));
    }
    git(
        cwd,
        &[
            "-c",
            "core.whitespace=cr-at-eol",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--check",
            parent,
            sha,
        ],
        env,
        None,
    )?;
    Ok(())
}

/// A worker usually answers with LF; a file that used CRLF keeps CRLF so only the changed lines differ.
pub(crate) fn keep_line_endings(before: Option<&str>, after: &str) -> String {
    match before {
        Some(text) if text.contains("\r\n") => after.replace("\r\n", "\n").replace('\n', "\r\n"),
        _ => after.to_string(),
    }
}

/// Applies a worker's edits to the listed files, commits them, checks scope and records the task branch.
pub(crate) fn apply(
    ctx: &crate::runner::Ctx<'_>,
    cwd: &Path,
    parent: &str,
    files: &[Snapshot],
    answer: &Value,
) -> Result<RunResult, RunFail> {
    let edits = answer.get("files").and_then(Value::as_array);
    let Some(edits) = edits.filter(|e| !e.is_empty() && e.len() <= files.len()) else {
        return Err(RunFail::Run("Worker returned no valid edits.".into()));
    };
    let mut seen: Vec<String> = Vec::new();
    for edit in edits {
        if (ctx.cancelled)() {
            return Err(RunFail::Aborted);
        }
        let path = edit.get("path").and_then(Value::as_str).unwrap_or("");
        let file = files.iter().find(|f| f.path == path);
        let content = edit.get("content").and_then(Value::as_str);
        let (Some(file), Some(content)) = (file, content) else {
            return Err(RunFail::Run(
                "Rejected edits outside the task file list.".into(),
            ));
        };
        if seen.iter().any(|s| s == path) {
            return Err(RunFail::Run(
                "Rejected edits outside the task file list.".into(),
            ));
        }
        seen.push(path.to_string());
        let text = keep_line_endings(file.content.as_deref(), content);
        check_text(&text)?;
        let hash = git(
            cwd,
            &["hash-object", "-w", "--stdin"],
            ctx.env,
            Some(text.as_bytes()),
        )?
        .trim()
        .to_string();
        let cacheinfo = format!("{},{hash},{}", file.mode, file.path);
        git(
            cwd,
            &["update-index", "--add", "--cacheinfo", &cacheinfo],
            ctx.env,
            None,
        )?;
    }
    let sha = commit(
        cwd,
        ctx.env,
        &[parent.to_string()],
        &format!("feat: implement mission task {}", ctx.task.id),
    )?;
    verify_scope(cwd, ctx.env, parent, &sha, &ctx.task.paths)?;
    let branch = format!("mission/{}/{}-{}", ctx.mission_id, ctx.task.id, ctx.token);
    if (ctx.cancelled)() {
        return Err(RunFail::Aborted);
    }
    let zeros = "0".repeat(sha.len());
    git(
        cwd,
        &["update-ref", &format!("refs/heads/{branch}"), &sha, &zeros],
        ctx.env,
        None,
    )?;
    Ok(RunResult {
        outcome: Outcome::Passed,
        sha: Some(sha),
        branch: Some(branch),
        summary:
            "Checkpoint saved. Scope and whitespace checks passed. Awaiting independent review."
                .into(),
    })
}
