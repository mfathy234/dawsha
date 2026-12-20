//! The rules behind a task's branch tools in the details panel: which tasks can be inspected or merged, the references a diff or
//! merge needs, and the sentences the merge asks before it runs. The git work itself is in the missions crate.

use std::path::{Path, PathBuf};

use dawsha_missions::merge::{TaskDiff, TaskRefs};
use dawsha_missions::paths::same_location;
use dawsha_missions::view::MissionView;

/// A task's diff as the details panel shows it: which mission and task it is for, and the changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownDiff {
    pub mission_id: String,
    pub index: usize,
    pub diff: TaskDiff,
}

/// The sentences a merge asks before it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeText {
    pub title: String,
    pub body: String,
    pub label: String,
}

/// Whether a task has a branch and a checkpoint, and no worker is running on it: the diff can be read.
pub fn can_inspect(m: &MissionView, index: usize) -> bool {
    m.tasks
        .get(index)
        .is_some_and(|t| t.branch.is_some() && t.checkpoint.is_some() && !t.active)
}

/// Only work the reviewer accepted, and that is not merged yet, is offered for merging.
pub fn can_merge(m: &MissionView, index: usize) -> bool {
    can_inspect(m, index)
        && m.tasks
            .get(index)
            .is_some_and(|t| t.state == "done" && t.merged_at.is_none())
}

/// The references a diff or a merge of the task at `index` needs. A merge also needs the task accepted and not merged yet;
/// the repository must still be one of the recent folders.
pub fn task_refs(
    m: &MissionView,
    index: usize,
    merging: bool,
    recent: &[String],
) -> Result<TaskRefs, String> {
    let task = m.plan.tasks.get(index).ok_or("Choose a task.")?;
    let progress = m.tasks.get(index).ok_or("Choose a task.")?;
    let base = m.plan.bases.as_ref().and_then(|b| b.get(&task.repo));
    let (Some(base), Some(branch), Some(checkpoint)) =
        (base, progress.branch.as_ref(), progress.checkpoint.as_ref())
    else {
        return Err("This task has no branch yet.".into());
    };
    if merging && (progress.state != "done" || progress.active) {
        return Err("Merge a task only after the reviewer has accepted it.".into());
    }
    if merging && progress.merged_at.is_some() {
        return Err("This task is already merged.".into());
    }
    if !recent
        .iter()
        .any(|folder| same_location(Path::new(folder), Path::new(&task.repo)))
    {
        return Err("The project for this task is no longer in Dawsha.".into());
    }
    Ok(TaskRefs {
        repo: PathBuf::from(&task.repo),
        base: base.clone(),
        checkpoint: checkpoint.clone(),
        branch: branch.clone(),
        task_id: task.id.clone(),
    })
}

/// The merge confirmation: the task named in the title, the branch and the checkout it goes into.
pub fn merge_text(task: &str, branch: &str, target: &str) -> MergeText {
    let into = if target.is_empty() {
        "the current checkout"
    } else {
        target
    };
    let on = if target.is_empty() {
        "the checked-out branch"
    } else {
        target
    };
    MergeText {
        title: format!("Merge {task}?"),
        body: format!(
            "Merge {branch} into {into} in your project? This creates a merge commit on {on}. If anything conflicts or you have uncommitted changes in these files, nothing is changed."
        ),
        label: format!("Merge {branch} into {}", if target.is_empty() { "checkout" } else { target }),
    }
}
