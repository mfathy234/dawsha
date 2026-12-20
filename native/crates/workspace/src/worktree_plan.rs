//! The cleanup plan the user's ticks make, and the sentences the confirm and result dialogs show.

use crate::worktree_health::{is_removable, is_risky, risk_reasons, CleanupCandidate};
use crate::worktree_plural::plural;

/// One worktree to remove, as the cleanup request carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupItem {
    pub path: String,
    pub branch: String,
    /// Remove even though the worktree is risky.
    pub force: bool,
    /// Also delete the branch, which is only done when it is merged.
    pub delete_branch: bool,
}

/// What the ticked rows will do, computed before anything is removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupPlan {
    pub items: Vec<CleanupItem>,
    /// Ticked worktrees that may lose work, for the extra confirm.
    pub risky: Vec<CleanupCandidate>,
    /// Folders that will be deleted.
    pub folders: Vec<String>,
    /// Branches that would be deleted if the box is ticked.
    pub merged_branches: Vec<String>,
}

/// The plan for the ticked rows that can be removed. Risky rows are forced; branches are deleted only when asked and merged.
pub fn cleanup_plan(
    candidates: &[CleanupCandidate],
    ticks: &[String],
    delete_branches: bool,
) -> CleanupPlan {
    let chosen: Vec<&CleanupCandidate> = candidates
        .iter()
        .filter(|candidate| ticks.contains(&candidate.path) && is_removable(candidate))
        .collect();
    CleanupPlan {
        items: chosen
            .iter()
            .map(|candidate| CleanupItem {
                path: candidate.path.clone(),
                branch: candidate.branch.clone(),
                force: is_risky(candidate),
                delete_branch: delete_branches && candidate.merged && !candidate.branch.is_empty(),
            })
            .collect(),
        risky: chosen
            .iter()
            .filter(|candidate| is_risky(candidate))
            .map(|candidate| (*candidate).clone())
            .collect(),
        folders: chosen
            .iter()
            .map(|candidate| candidate.path.clone())
            .collect(),
        merged_branches: chosen
            .iter()
            .filter(|candidate| candidate.merged && !candidate.branch.is_empty())
            .map(|candidate| candidate.branch.clone())
            .collect(),
    }
}

/// "Remove 3 worktrees".
pub fn remove_label(count: usize) -> String {
    format!("Remove {}", plural(count, "worktree", "worktrees"))
}

/// "Clean up worktrees in <project>".
pub fn cleanup_title(project: &str) -> String {
    format!("Clean up worktrees in {project}")
}

/// The branch name, or "(detached head)" for a worktree without one.
pub fn branch_label(candidate: &CleanupCandidate) -> &str {
    if candidate.branch.is_empty() {
        "(detached head)"
    } else {
        &candidate.branch
    }
}

/// The confirm note for a removal where every row is merged, clean and pushed.
pub const SAFE_REMOVAL_NOTE: &str = "Their branches are merged and they have no uncommitted or unpushed work. The folders are deleted, including ignored files such as .env, and git forgets the worktrees. Pushed or merged commits are not affected.";

/// The confirm note for a removal where some row may hold work that exists nowhere else.
pub const RISKY_REMOVAL_NOTE: &str = "Some of these may hold work that exists nowhere else. The folders are deleted, including ignored files such as .env, and git forgets the worktrees.";

/// "Remove 3 worktrees?"
pub fn confirm_removal_title(count: usize) -> String {
    format!("{}?", remove_label(count))
}

/// The note the confirm dialog shows: the risky wording when any row may lose work.
pub fn confirm_removal_body(plan: &CleanupPlan) -> &'static str {
    if plan.risky.is_empty() {
        SAFE_REMOVAL_NOTE
    } else {
        RISKY_REMOVAL_NOTE
    }
}

/// The second confirm's sentence: what each risky worktree would lose.
pub fn confirm_risks_body(risky: &[CleanupCandidate]) -> String {
    let parts: Vec<String> = risky
        .iter()
        .map(|candidate| {
            format!(
                "{} ({})",
                branch_label(candidate),
                risk_reasons(candidate).join(", ")
            )
        })
        .collect();
    format!("This work will be lost for good: {}.", parts.join("; "))
}

/// The second confirm's button: names the one branch, or counts the worktrees.
pub fn confirm_risks_label(risky: &[CleanupCandidate]) -> String {
    match risky {
        [only] => format!("Remove {} and lose its work", branch_label(only)),
        many => format!("Remove {} worktrees and lose their work", many.len()),
    }
}

/// "Also delete the merged branches (a, b)"
pub fn branch_option_label(merged: &[String]) -> String {
    if merged.is_empty() {
        "Also delete the merged branches".to_string()
    } else {
        format!("Also delete the merged branches ({})", merged.join(", "))
    }
}
