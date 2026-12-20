//! Tests for a task's branch rules: which tasks can be inspected or merged, the references a diff or merge needs, and the merge
//! confirmation text the window asks before it merges.

use std::collections::BTreeMap;

use dawsha_desktop::missions_ui::tasks::{can_inspect, can_merge, merge_text, task_refs};
use dawsha_missions::view::{MissionView, TaskView};
use dawsha_missions::{Autonomy, MissionTask, Plan, Worker};

fn repo() -> String {
    let folder = std::env::temp_dir().join(format!("dawsha-tasks-repo-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a temp repository folder");
    folder.to_string_lossy().into_owned()
}

fn task(id: &str) -> MissionTask {
    MissionTask {
        id: id.into(),
        title: "Add the badge".into(),
        milestone: "1. Setup".into(),
        repo: repo(),
        paths: vec!["a.txt".into()],
        needs: Vec::new(),
        tests: vec!["works".into()],
        minutes: 30,
        quota: 5,
        verify_command: None,
    }
}

fn branched(state: &str) -> TaskView {
    TaskView {
        state: state.into(),
        branch: Some("mission/m1/t1".into()),
        checkpoint: Some("sha1".into()),
        ..TaskView::default()
    }
}

fn mission(progress: TaskView) -> MissionView {
    MissionView {
        id: "m1".into(),
        revision: 3,
        status: "paused".into(),
        plan: Plan {
            bases: Some(BTreeMap::from([(repo(), "base1".to_string())])),
            title: "Ship the badge".into(),
            constraints: String::new(),
            tasks: vec![task("t1")],
            workers: vec![Worker {
                id: "claude-implementer".into(),
                provider: "claude".into(),
                model: Some("sonnet".into()),
            }],
            reserve: 20,
            retries: 1,
            parallel: 1,
            autonomy: Autonomy::Step,
            allow_switch: None,
        },
        tasks: vec![progress],
        waiting: None,
        events: Vec::new(),
    }
}

#[test]
fn a_task_without_a_branch_or_checkpoint_cannot_be_inspected() {
    let m = mission(TaskView {
        state: "work".into(),
        ..TaskView::default()
    });
    assert!(!can_inspect(&m, 0));
    assert_eq!(
        task_refs(&m, 0, false, &[repo()]),
        Err("This task has no branch yet.".into())
    );
}

#[test]
fn a_running_task_cannot_be_inspected_yet() {
    let mut progress = branched("work");
    progress.active = true;
    assert!(!can_inspect(&mission(progress), 0));
}

#[test]
fn only_an_accepted_unmerged_task_can_be_merged() {
    assert!(can_merge(&mission(branched("done")), 0));
    assert!(!can_merge(&mission(branched("review")), 0));
    let mut merged = branched("done");
    merged.merged_at = Some(1);
    assert!(!can_merge(&mission(merged), 0));
}

#[test]
fn a_diff_reads_the_task_against_its_base_in_a_recent_folder() {
    let m = mission(branched("review"));
    let refs = task_refs(&m, 0, false, &[repo()]).expect("the task can be read");
    assert_eq!(refs.repo, std::path::PathBuf::from(repo()));
    assert_eq!(refs.base, "base1");
    assert_eq!(refs.checkpoint, "sha1");
    assert_eq!(refs.branch, "mission/m1/t1");
    assert_eq!(refs.task_id, "t1");
}

#[test]
fn a_merge_waits_for_the_reviewer_and_refuses_a_merged_task() {
    let m = mission(branched("review"));
    assert_eq!(
        task_refs(&m, 0, true, &[repo()]),
        Err("Merge a task only after the reviewer has accepted it.".into())
    );
    let mut merged = branched("done");
    merged.merged_at = Some(1);
    assert_eq!(
        task_refs(&mission(merged), 0, true, &[repo()]),
        Err("This task is already merged.".into())
    );
}

#[test]
fn a_repository_that_is_no_longer_a_recent_folder_is_refused() {
    let m = mission(branched("done"));
    assert_eq!(
        task_refs(&m, 0, true, &["/elsewhere".into()]),
        Err("The project for this task is no longer in Dawsha.".into())
    );
}

#[test]
fn the_merge_confirmation_names_the_branch_and_the_checkout() {
    let text = merge_text("Add the badge", "mission/m1/t1", "main");
    assert_eq!(text.title, "Merge Add the badge?");
    assert_eq!(text.label, "Merge mission/m1/t1 into main");
    assert!(text.body.contains("creates a merge commit on main"));
    let detached = merge_text("Add the badge", "mission/m1/t1", "");
    assert_eq!(detached.label, "Merge mission/m1/t1 into checkout");
    assert!(detached.body.contains("the checked-out branch"));
}
