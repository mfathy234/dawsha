//! What a pane's header says in words: the branch line and the note about an ended or scrolled pane.

use crate::app::{App, PaneGitStatus};
use crate::pane::Pane;

use super::files_profiler::grouped;

pub(super) fn git_line(app: &App, pane: &Pane) -> Option<(String, bool)> {
    let launch = pane.launch.as_ref()?;
    let status = app
        .pane_git_roots
        .get(&launch.cwd)
        .and_then(|root| app.pane_git_status.get(root))
        .or_else(|| app.pane_git_status.get(&launch.cwd))?;
    match status {
        PaneGitStatus::Ready(status) => {
            let branch = status.info.branch.as_deref()?;
            let counts = [
                (status.info.files.len() as u64, "changed"),
                (status.info.ahead, "ahead"),
                (status.info.behind, "behind"),
            ];
            let line = counts
                .iter()
                .filter(|(count, _)| *count > 0)
                .fold(branch.to_string(), |line, (count, word)| {
                    format!("{line} · {} {word}", grouped(*count))
                });
            Some((line, true))
        }
        PaneGitStatus::Failed(error) => Some((format!("Git: {error}"), false)),
        PaneGitStatus::NotRepository => None,
    }
}

/// How many files of the pane's folder are changed, once Git has been read.
pub(super) fn changed_files(app: &App, pane: &Pane) -> usize {
    let Some(launch) = pane.launch.as_ref() else {
        return 0;
    };
    let status = app
        .pane_git_roots
        .get(&launch.cwd)
        .and_then(|root| app.pane_git_status.get(root))
        .or_else(|| app.pane_git_status.get(&launch.cwd));
    match status {
        Some(PaneGitStatus::Ready(status)) => status.info.files.len(),
        _ => 0,
    }
}

/// The branch of the pane's folder, once Git has been read.
pub(super) fn branch_of<'a>(app: &'a App, pane: &Pane) -> Option<&'a str> {
    let launch = pane.launch.as_ref()?;
    let status = app
        .pane_git_roots
        .get(&launch.cwd)
        .and_then(|root| app.pane_git_status.get(root))
        .or_else(|| app.pane_git_status.get(&launch.cwd))?;
    match status {
        PaneGitStatus::Ready(status) => status.info.branch.as_deref(),
        _ => None,
    }
}

pub(super) fn note(pane: &Pane, long: bool) -> Option<String> {
    if pane.missing.is_some() {
        return None;
    }
    if let Some(code) = pane.exit {
        return Some(match (long, code) {
            (true, Some(c)) => format!("Ended with code {c}. Press Enter to close."),
            (true, None) => "Ended. Press Enter to close.".into(),
            (false, _) => "Exited".into(),
        });
    }
    let lines = if pane.offset == 1 { "line" } else { "lines" };
    (pane.offset > 0).then(|| {
        if long {
            format!(
                "{} {lines} back. Type or Shift+PageDown to return.",
                pane.offset
            )
        } else {
            format!("{} {lines} back", pane.offset)
        }
    })
}
