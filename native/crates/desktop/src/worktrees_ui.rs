//! The Clean up worktrees dialog's state: the listed worktrees, the ticks, the filter, and the two confirms before anything is
//! removed. The rules (what is removable, what is risky, what a removal does) come from the workspace crate; this only keeps
//! the dialog's choices and the sentences it shows.

use dawsha_workspace::{
    badges_of, branch_label, candidate_detail, cleanup_plan, confirm_removal_body,
    confirm_removal_title, confirm_risks_body, confirm_risks_label, initial_ticks, is_removable,
    is_risky, remove_label, ticked_all, toggled, visible_candidates, Badge, CleanupCandidate,
    CleanupList, CleanupPlan, WorktreeFilter,
};

/// The sentence under the title of the dialog.
pub const CLEANUP_INTRO: &str = "Worktrees that are merged and clean are ticked. Risky ones are never ticked and ask once more. A worktree a session is using cannot be removed.";
/// The same sentence where work is never thrown away.
pub const KEEPING_INTRO: &str = "Worktrees that are merged and clean are ticked. A worktree with unsaved or unpushed work, or one a session is using, is kept.";
/// The title of the extra confirm for worktrees that may lose work.
pub const CONFIRM_RISKS_TITLE: &str = "Remove worktrees that may lose work?";
/// The title of the results dialog shown when a removal kept some worktrees.
pub const RESULTS_TITLE: &str = "Worktree cleanup results";
/// The filter chips, in the order the dialog shows them.
pub const FILTERS: [(WorktreeFilter, &str); 3] = [
    (WorktreeFilter::All, "All"),
    (WorktreeFilter::Safe, "Merged & clean"),
    (WorktreeFilter::Risky, "Risky"),
];

/// Which confirm waits: the removal itself, or the extra one for work that may be lost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CleanupAsk {
    Removal(CleanupPlan),
    Risks(CleanupPlan),
}

/// One row of the list, ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupRow {
    pub path: String,
    pub branch: String,
    pub folder: String,
    pub badges: Vec<Badge>,
    pub detail: String,
    pub ticked: bool,
    pub removable: bool,
    pub risky: bool,
}

/// The dialog's state for one project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupState {
    pub project: String,
    pub folder: String,
    pub candidates: Vec<CleanupCandidate>,
    pub ticks: Vec<String>,
    pub filter: WorktreeFilter,
    pub delete_branches: bool,
    pub status: String,
    pub busy: bool,
    pub ask: Option<CleanupAsk>,
    /// A worktree with unsaved or unpushed work cannot be ticked, so it is never deleted.
    pub keep_risky: bool,
}

/// The last path segment: the folder's own name.
pub fn folder_name(path: &str) -> String {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_string()
}

/// The sentence for a project with no linked worktrees.
pub fn empty_text(project: &str) -> String {
    format!("{project} has no linked worktrees.")
}

/// The one-line result of a removal, naming what was kept and why when some were.
pub fn result_summary(removed: usize, branches: usize, kept: &[String]) -> String {
    let base = format!("Removed {}", plural(removed, "worktree", "worktrees"));
    let branch_part = if branches > 0 {
        format!(" and {}", plural(branches, "branch", "branches"))
    } else {
        String::new()
    };
    let kept_part = match kept.first() {
        Some(error) => format!(
            " {} kept: {error}",
            plural(kept.len(), "worktree was", "worktrees were")
        ),
        None => String::new(),
    };
    format!("{base}{branch_part}.{kept_part}")
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

impl CleanupState {
    /// The dialog for a listing: safe rows start ticked, risky ones never do.
    pub fn new(project: &str, folder: &str, list: &CleanupList) -> Self {
        Self {
            project: project.to_string(),
            folder: folder.to_string(),
            candidates: list.candidates.clone(),
            ticks: initial_ticks(&list.candidates),
            filter: WorktreeFilter::All,
            delete_branches: false,
            status: list.fetch_error.clone().unwrap_or_default(),
            busy: false,
            ask: None,
            keep_risky: false,
        }
    }

    /// The rows the current filter shows, with their ticks and badges.
    pub fn rows(&self, now: i64) -> Vec<CleanupRow> {
        visible_candidates(&self.candidates, self.filter)
            .into_iter()
            .map(|candidate| CleanupRow {
                path: candidate.path.clone(),
                branch: branch_label(candidate).to_string(),
                folder: folder_name(&candidate.path),
                badges: badges_of(candidate),
                detail: candidate_detail(candidate, now),
                ticked: self.ticks.contains(&candidate.path),
                removable: self.offered(candidate),
                risky: is_risky(candidate),
            })
            .collect()
    }

    /// How many rows each filter chip shows, in [`FILTERS`] order.
    pub fn filter_counts(&self) -> Vec<(WorktreeFilter, &'static str, usize)> {
        FILTERS
            .iter()
            .map(|(filter, label)| {
                (
                    *filter,
                    *label,
                    visible_candidates(&self.candidates, *filter).len(),
                )
            })
            .collect()
    }

    /// Whether the row may be ticked at all.
    fn offered(&self, candidate: &CleanupCandidate) -> bool {
        is_removable(candidate) && !(self.keep_risky && is_risky(candidate))
    }

    /// Whether every removable row the filter shows is ticked.
    pub fn all_shown_ticked(&self) -> bool {
        let shown: Vec<&CleanupCandidate> = visible_candidates(&self.candidates, self.filter)
            .into_iter()
            .filter(|candidate| self.offered(candidate))
            .collect();
        !shown.is_empty()
            && shown
                .iter()
                .all(|candidate| self.ticks.contains(&candidate.path))
    }

    /// The plan the ticks make now.
    pub fn plan(&self) -> CleanupPlan {
        cleanup_plan(&self.candidates, &self.ticks, self.delete_branches)
    }

    /// Ticks or unticks one row. A row that cannot be removed stays unticked.
    pub fn toggle(&mut self, path: &str, on: bool) {
        let candidate_ok = self
            .candidates
            .iter()
            .any(|candidate| candidate.path == path && self.offered(candidate));
        if candidate_ok || !on {
            self.ticks = toggled(&self.ticks, path, on);
        }
    }

    /// Ticks or unticks every removable row the filter shows.
    pub fn toggle_shown(&mut self, on: bool) {
        let shown: Vec<CleanupCandidate> = visible_candidates(&self.candidates, self.filter)
            .into_iter()
            .filter(|candidate| !on || self.offered(candidate))
            .cloned()
            .collect();
        self.ticks = ticked_all(&self.ticks, &shown, on);
    }

    /// Replaces the listing after a refresh: ticks on rows still removable are kept, and new safe rows start ticked.
    pub fn refreshed(&mut self, list: &CleanupList) {
        let known: Vec<String> = self
            .candidates
            .iter()
            .map(|candidate| candidate.path.clone())
            .collect();
        let fresh: Vec<CleanupCandidate> = list
            .candidates
            .iter()
            .filter(|candidate| !known.contains(&candidate.path))
            .cloned()
            .collect();
        let kept: Vec<String> = self
            .ticks
            .iter()
            .filter(|path| {
                list.candidates
                    .iter()
                    .any(|candidate| &candidate.path == *path && self.offered(candidate))
            })
            .cloned()
            .collect();
        let mut ticks = kept;
        for path in initial_ticks(&fresh) {
            if !ticks.contains(&path) {
                ticks.push(path);
            }
        }
        self.candidates = list.candidates.clone();
        self.ticks = ticks;
        self.status = list.fetch_error.as_deref().map_or_else(
            || "Up to date with the remote.".to_string(),
            |error| format!("Could not fetch: {error}"),
        );
    }

    /// The button label: "Remove 2 worktrees".
    pub fn remove_button(&self) -> String {
        remove_label(self.plan().items.len())
    }
}

/// The copy of the removal confirm: its title, its body and its button, naming the folders as well.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalCopy {
    pub title: String,
    pub body: String,
    pub button: String,
    pub folders: Vec<String>,
}

/// Names the branches that go with the folders, when the person ticked that.
fn lost_branches(plan: &CleanupPlan) -> String {
    let branches: Vec<&str> = plan
        .items
        .iter()
        .filter(|item| item.delete_branch)
        .map(|item| item.branch.as_str())
        .collect();
    match branches.as_slice() {
        [] => String::new(),
        [only] => format!(" The branch {only} is deleted too."),
        many => format!(" These branches are deleted too: {}.", many.join(", ")),
    }
}

/// The copy of the removal confirm for a plan.
pub fn removal_copy(plan: &CleanupPlan) -> RemovalCopy {
    RemovalCopy {
        title: confirm_removal_title(plan.items.len()),
        body: format!("{}{}", confirm_removal_body(plan), lost_branches(plan)),
        button: remove_label(plan.items.len()),
        folders: plan.folders.clone(),
    }
}

/// The copy of the extra confirm: the risky worktrees named with their reasons, and the button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RisksCopy {
    pub title: &'static str,
    pub body: String,
    pub button: String,
}

/// The copy of the extra confirm for a plan, or None when nothing in it may lose work.
pub fn risks_copy(plan: &CleanupPlan) -> Option<RisksCopy> {
    if plan.risky.is_empty() {
        return None;
    }
    Some(RisksCopy {
        title: CONFIRM_RISKS_TITLE,
        body: confirm_risks_body(&plan.risky),
        button: confirm_risks_label(&plan.risky),
    })
}

/// Whether the branch box can be ticked: only when some ticked worktree is merged.
pub fn can_delete_branches(plan: &CleanupPlan) -> bool {
    !plan.merged_branches.is_empty()
}

/// The text next to the branch box.
pub fn branch_box_text(plan: &CleanupPlan) -> String {
    dawsha_workspace::branch_option_label(&plan.merged_branches)
}
