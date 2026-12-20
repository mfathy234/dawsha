//! A project file's text at the merge base with main, next to its working copy, for the Files diff view.

use crate::read::{read_resolved, Unreadable, MAX_READ_BYTES};
use crate::resolve::{resolve_project_file, MissingFile};
use dawsha_git::{repo_root, run_git, QUICK_TIMEOUT};
use std::path::Path;

/// Why a file has no base text to compare with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseReason {
    /// The folder is not a git checkout, so there is no base at all.
    NoRepo,
    /// The base text is over the read cap.
    Large,
}

/// The base text (None for a file that is new on this branch) next to the working copy's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgainstBase {
    pub base: Option<String>,
    pub text: String,
    pub deleted: bool,
    pub reason: Option<BaseReason>,
}

const NO_BASE_REFS: [&str; 3] = ["origin/main", "main", "master"];

fn has_head(root: &Path) -> bool {
    run_git(
        root,
        &["rev-parse", "--verify", "-q", "HEAD"],
        QUICK_TIMEOUT,
    )
    .is_ok()
}

/// The commit where this branch left main, looked up in origin/main, main and master in that order. HEAD when none
/// of them exists, and None when the repository has no commit yet.
pub fn merge_base(root: &Path) -> Option<String> {
    if !has_head(root) {
        return None;
    }
    for reference in NO_BASE_REFS {
        let commit = format!("{reference}^{{commit}}");
        if run_git(
            root,
            &["rev-parse", "--verify", "-q", &commit],
            QUICK_TIMEOUT,
        )
        .is_err()
        {
            continue;
        }
        if let Ok(output) = run_git(root, &["merge-base", "HEAD", reference], QUICK_TIMEOUT) {
            let base = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !base.is_empty() {
                return Some(base);
            }
        }
    }
    Some("HEAD".to_string())
}

fn show_at(root: &Path, base: &str, rel: &str) -> Result<String, String> {
    let spec = format!("{base}:{rel}");
    let output = run_git(root, &["show", &spec], QUICK_TIMEOUT)?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn base_of(root: &Path, base: &str, rel: &str) -> Result<Option<String>, BaseReason> {
    match show_at(root, base, rel) {
        Ok(text) if u64::try_from(text.len()).unwrap_or(u64::MAX) > MAX_READ_BYTES => {
            Err(BaseReason::Large)
        }
        Ok(text) => Ok(Some(text)),
        Err(message) if message.contains("too large") => Err(BaseReason::Large),
        Err(_) => Ok(None),
    }
}

/// The file's text at the merge base next to its working copy. A file gone from disk gives its base text next to an
/// empty file, so the Files view can show what was deleted.
pub fn file_against_base(folder: &str, path: &str) -> Result<AgainstBase, String> {
    let target = match resolve_project_file(folder, path) {
        Ok(target) => target,
        Err(error) => {
            return match error.missing {
                Some(missing) => deleted_against_base(&missing, &error.message),
                None => Err(error.message),
            }
        }
    };
    let current = read_resolved(&target)?;
    let text = current.text.ok_or_else(|| match current.reason {
        Some(Unreadable::Large) => "File is too large to compare.".to_string(),
        Some(Unreadable::Encoding) => "File is not UTF-8.".to_string(),
        _ => "File is binary.".to_string(),
    })?;
    let Some(root) = repo_root(folder) else {
        return Ok(AgainstBase {
            base: None,
            text,
            deleted: false,
            reason: Some(BaseReason::NoRepo),
        });
    };
    let root = Path::new(&root);
    let Some(base) = merge_base(root) else {
        return Ok(AgainstBase {
            base: None,
            text,
            deleted: false,
            reason: None,
        });
    };
    Ok(match base_of(root, &base, &target.real_rel) {
        Ok(base) => AgainstBase {
            base,
            text,
            deleted: false,
            reason: None,
        },
        Err(reason) => AgainstBase {
            base: None,
            text,
            deleted: false,
            reason: Some(reason),
        },
    })
}

fn deleted_against_base(missing: &MissingFile, error: &str) -> Result<AgainstBase, String> {
    let base = merge_base(&missing.root).ok_or_else(|| error.to_string())?;
    let shown = show_at(&missing.root, &base, &missing.rel).map_err(|_| error.to_string())?;
    if u64::try_from(shown.len()).unwrap_or(u64::MAX) > MAX_READ_BYTES {
        return Err(error.to_string());
    }
    Ok(AgainstBase {
        base: Some(shown),
        text: String::new(),
        deleted: true,
        reason: None,
    })
}
