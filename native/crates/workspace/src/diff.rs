//! A file's diff since a session started: against the starting commit, or against HEAD when the file has no uncommitted change.

use crate::fsutil::text_file;
use crate::resolve::checked_relative;
use dawsha_git::{repo_status, run_git, SessionBaseline, QUICK_TIMEOUT};
use std::path::Path;

/// The most characters of a diff returned; a bigger one is cut here.
pub const MAX_DIFF_CHARS: usize = 200_000;

fn commit_exists(root: &Path, reference: &str) -> bool {
    run_git(
        root,
        &["cat-file", "-e", &format!("{reference}^{{commit}}")],
        QUICK_TIMEOUT,
    )
    .is_ok()
}

fn has_head(root: &Path) -> bool {
    run_git(
        root,
        &["rev-parse", "--verify", "-q", "HEAD"],
        QUICK_TIMEOUT,
    )
    .is_ok()
}

fn diff_text(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = run_git(root, args, QUICK_TIMEOUT)?;
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text.chars().take(MAX_DIFF_CHARS).collect())
}

/// The diff a new file would show: every line added, with the same header git uses.
pub fn as_added_diff(path: &str, text: &str) -> String {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    let mut out = vec![
        "--- /dev/null".to_string(),
        format!("+++ b/{path}"),
        format!("@@ -0,0 +1,{} @@", lines.len()),
    ];
    out.extend(lines.iter().map(|line| format!("+{line}")));
    out.join("\n")
}

fn committed_since(
    root: &Path,
    rel: &str,
    baseline: Option<&SessionBaseline>,
) -> Result<String, String> {
    match baseline.and_then(|start| start.reference.as_deref()) {
        Some(reference) if commit_exists(root, reference) => {
            diff_text(root, &["diff", reference, "--no-color", "--", rel])
        }
        _ => Ok(String::new()),
    }
}

/// The diff of one project file since the session's starting point. Without a change to the file in git's status, it
/// shows what was committed since the start; a file with no change at all gives an empty text.
pub fn file_diff_since(
    folder: &str,
    path: &str,
    baseline: Option<&SessionBaseline>,
) -> Result<String, String> {
    let rel = checked_relative(path)?;
    let status = repo_status(folder)?;
    let root = Path::new(&status.root);
    let Some(entry) = status.info.files.iter().find(|file| file.path == rel) else {
        return committed_since(root, &rel, baseline);
    };
    if entry.untracked {
        return Ok(text_file(&root.join(&entry.path))
            .map_or_else(String::new, |text| as_added_diff(&entry.path, &text)));
    }
    let reference = baseline
        .and_then(|start| start.reference.as_deref())
        .filter(|reference| commit_exists(root, reference))
        .map(str::to_string)
        .or_else(|| has_head(root).then(|| "HEAD".to_string()));
    let mut args = vec![
        "diff".to_string(),
        reference.unwrap_or_else(|| "--cached".to_string()),
    ];
    args.extend(["--no-color", "-M", "--"].map(str::to_string));
    if let Some(orig) = &entry.orig_path {
        args.push(orig.clone());
    }
    args.push(entry.path.clone());
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    diff_text(root, &borrowed)
}
