//! What git knows about a linked worktree, and whether removing it could lose work: the risk rules, the row badges and the filters.

use crate::worktree_plural::plural;

/// Everything the cleanup view and the removal check need to know about one linked worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupCandidate {
    pub path: String,
    /// Empty for a detached head.
    pub branch: String,
    /// The branch is contained in the project's default branch, or its pull request was merged.
    pub merged: bool,
    pub size_bytes: u64,
    /// The folder was too big to count in full, so the size is a lower bound.
    pub size_capped: bool,
    /// Milliseconds since the Unix epoch.
    pub created_at: i64,
    /// Uncommitted and untracked files.
    pub dirty_files: usize,
    /// Git-ignored files that are not build or dependency folders, such as .env.
    pub ignored_files: usize,
    /// The first few of those, by path.
    pub ignored_names: Vec<String>,
    /// Files git was told to ignore changes in (skip-worktree or assume-unchanged) are present.
    pub hidden_edits: bool,
    /// git could answer every question about the folder.
    pub status_known: bool,
    pub locked: bool,
    /// The folder is gone and git only remembers it.
    pub missing: bool,
    /// Commits on no remote branch and not in the default branch.
    pub ahead: usize,
    pub has_upstream: bool,
    /// A running Dawsha session uses the folder.
    pub in_use: bool,
}

/// Uncommitted changes, commits that exist nowhere else, a lock, or a state git could not confirm. A folder that is gone has nothing to lose.
pub fn is_risky(candidate: &CleanupCandidate) -> bool {
    !candidate.missing
        && (!candidate.status_known
            || candidate.locked
            || candidate.dirty_files > 0
            || candidate.ignored_files > 0
            || candidate.ahead > 0
            || (!candidate.has_upstream && !candidate.merged))
}

/// The folder is gone, or git confirmed the branch is merged and the tree is clean with nothing unpushed.
pub fn is_safe(candidate: &CleanupCandidate) -> bool {
    candidate.missing
        || (candidate.status_known
            && candidate.merged
            && candidate.dirty_files == 0
            && candidate.ignored_files == 0
            && candidate.ahead == 0
            && !candidate.locked)
}

/// A worktree a running session uses is never offered for removal.
pub fn is_removable(candidate: &CleanupCandidate) -> bool {
    !candidate.in_use
}

/// The filter chips above the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorktreeFilter {
    All,
    Safe,
    Risky,
}

/// Whether a row shows under a filter.
pub fn matches_filter(candidate: &CleanupCandidate, filter: WorktreeFilter) -> bool {
    match filter {
        WorktreeFilter::Safe => is_safe(candidate) && is_removable(candidate),
        WorktreeFilter::Risky => is_risky(candidate),
        WorktreeFilter::All => true,
    }
}

/// The rows a filter shows, in their order.
pub fn visible_candidates(
    candidates: &[CleanupCandidate],
    filter: WorktreeFilter,
) -> Vec<&CleanupCandidate> {
    candidates
        .iter()
        .filter(|candidate| matches_filter(candidate, filter))
        .collect()
}

/// Rows start ticked when they are safe to remove and no session uses them.
pub fn initial_ticks(candidates: &[CleanupCandidate]) -> Vec<String> {
    candidates
        .iter()
        .filter(|candidate| is_safe(candidate) && is_removable(candidate))
        .map(|candidate| candidate.path.clone())
        .collect()
}

/// The ticks with one row turned on or off; the old set is left as it was.
pub fn toggled(ticks: &[String], path: &str, on: bool) -> Vec<String> {
    let mut next: Vec<String> = ticks.to_vec();
    apply_tick(&mut next, path, on);
    next
}

fn apply_tick(ticks: &mut Vec<String>, path: &str, on: bool) {
    let present = ticks.iter().any(|tick| tick == path);
    if on && !present {
        ticks.push(path.to_string());
    } else if !on {
        ticks.retain(|tick| tick != path);
    }
}

/// Ticks or unticks every row of a group at once; rows a session uses are never ticked.
pub fn ticked_all(ticks: &[String], rows: &[CleanupCandidate], on: bool) -> Vec<String> {
    let mut next: Vec<String> = ticks.to_vec();
    for row in rows.iter().filter(|row| is_removable(row)) {
        apply_tick(&mut next, &row.path, on);
    }
    next
}

/// ".env and 2 more": the first ignored file, and how many others there are.
pub fn ignored_summary(candidate: &CleanupCandidate) -> String {
    let first = candidate
        .ignored_names
        .first()
        .map_or("ignored files", String::as_str);
    let more = candidate.ignored_files.saturating_sub(1);
    if more > 0 {
        format!("{first} and {more} more")
    } else {
        first.to_string()
    }
}

/// The tone of a row chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Good,
    Warn,
    Info,
}

/// One chip on a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    pub label: String,
    pub tone: BadgeTone,
}

fn badge(label: String, tone: BadgeTone) -> Badge {
    Badge { label, tone }
}

/// The chips on a row, most important first.
pub fn badges_of(candidate: &CleanupCandidate) -> Vec<Badge> {
    let mut badges = Vec::new();
    if candidate.in_use {
        badges.push(badge("In use".into(), BadgeTone::Info));
    }
    if candidate.missing {
        badges.push(badge("Folder missing".into(), BadgeTone::Good));
    }
    if candidate.merged {
        badges.push(badge("Merged".into(), BadgeTone::Good));
    }
    if candidate.missing {
        return badges;
    }
    badges.extend(work_badges(candidate));
    badges
}

/// The badges for the work left in a present worktree: unknown status, lock, changes, unpushed commits.
fn work_badges(candidate: &CleanupCandidate) -> Vec<Badge> {
    let mut badges = Vec::new();
    if !candidate.status_known {
        badges.push(badge("Status unknown".into(), BadgeTone::Warn));
    }
    if candidate.locked {
        badges.push(badge("Locked".into(), BadgeTone::Warn));
    }
    if candidate.dirty_files > 0 {
        badges.push(badge(
            plural(
                candidate.dirty_files,
                "uncommitted file",
                "uncommitted files",
            ),
            BadgeTone::Warn,
        ));
    }
    if candidate.ignored_files > 0 {
        badges.push(badge(
            format!(
                "{} ({})",
                plural(candidate.ignored_files, "ignored file", "ignored files"),
                ignored_summary(candidate)
            ),
            BadgeTone::Warn,
        ));
    }
    if candidate.ahead > 0 {
        badges.push(badge(
            plural(candidate.ahead, "unpushed commit", "unpushed commits"),
            BadgeTone::Warn,
        ));
    }
    if !candidate.has_upstream && !candidate.merged {
        badges.push(badge("Never pushed".into(), BadgeTone::Warn));
    }
    badges
}

/// Why removing a risky worktree would lose something, as short phrases.
pub fn risk_reasons(candidate: &CleanupCandidate) -> Vec<String> {
    if !is_risky(candidate) {
        return Vec::new();
    }
    let mut reasons = Vec::new();
    if !candidate.status_known {
        reasons.push("its state could not be read".to_string());
    }
    if candidate.locked {
        reasons.push("it is locked".to_string());
    }
    if candidate.dirty_files > 0 {
        reasons.push(plural(
            candidate.dirty_files,
            "uncommitted file",
            "uncommitted files",
        ));
    }
    if candidate.ignored_files > 0 {
        reasons.push(format!(
            "{} git does not track ({})",
            plural(candidate.ignored_files, "ignored file", "ignored files"),
            ignored_summary(candidate)
        ));
    }
    if candidate.ahead > 0 {
        reasons.push(plural(
            candidate.ahead,
            "unpushed commit",
            "unpushed commits",
        ));
    }
    if !candidate.has_upstream && !candidate.merged {
        reasons.push("its branch was never pushed or merged".to_string());
    }
    reasons
}
