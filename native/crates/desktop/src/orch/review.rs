//! The changes of a run's collecting branch, read with git that only looks. Slow, so never on the window's thread.

use super::screen::ReviewFile;
use dawsha_git::{check_local, run_git, QUICK_TIMEOUT};
use std::path::Path;

/// Files read at most, and the characters of each one's diff.
const FILES: usize = 40;
const PATCH_CHARS: usize = 20_000;

fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    let output = run_git(folder, args, QUICK_TIMEOUT)
        .map_err(|_| "Git could not read the branch of this run.".to_owned())?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
/// A name git cannot take for an option or a range.
fn plain_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && !name.contains("..")
}

/// What `branch` holds over `base`, or over where it left the current branch when the run kept no base.
pub fn changes(project: &str, base: Option<&str>, branch: &str) -> Result<Vec<ReviewFile>, String> {
    let folder = Path::new(project);
    if !dawsha_core::local_path::is_local(folder) {
        return Err("Network and device paths are not used.".to_owned());
    }
    check_local(folder)?;
    if !plain_name(branch) || !base.is_none_or(plain_name) {
        return Err("This run has no branch to review.".to_owned());
    }
    let range = match base {
        Some(base) => format!("{base}..{branch}"),
        None => format!("HEAD...{branch}"),
    };
    let common = [
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
        &range,
    ];
    let named = git(
        folder,
        &[&common[..], &["--name-status", "-z", "--"]].concat(),
    )?;
    let fields: Vec<&str> = named.split('\0').filter(|f| !f.is_empty()).collect();
    let mut files = Vec::new();
    for pair in fields.chunks(2).take(FILES) {
        let [code, path] = pair else { break };
        let patch = git(folder, &[&common[..], &["--", path]].concat())?;
        files.push(ReviewFile {
            path: (*path).to_owned(),
            status: status(code).to_owned(),
            patch: patch.chars().take(PATCH_CHARS).collect(),
        });
    }
    Ok(files)
}

fn status(code: &str) -> &'static str {
    match code.chars().next() {
        Some('A') => "added",
        Some('D') => "deleted",
        _ => "modified",
    }
}
