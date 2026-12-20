//! The mission store: transactional claims, approval, replanning, reservations, restart recovery and the quota gate.

mod common;

use common::{limits, plan, task, temp_folder, worker};
use dawsha_missions::dispatch::Outcome;
use dawsha_missions::model::Worker;
use dawsha_missions::model::{validate_plan, Plan};
use dawsha_missions::quota::LimitStore;
use dawsha_missions::state::{MissionStatus, Phase, TaskState};
use dawsha_missions::store::MissionStore;
use std::collections::HashSet;

fn any_worker(_: &Worker, _: &dawsha_missions::model::MissionTask, _: Phase) -> bool {
    true
}

fn store() -> MissionStore {
    MissionStore::open_in_memory().expect("in-memory store")
}

fn claim(
    s: &mut MissionStore,
    id: &str,
    limits: &LimitStore,
    now: i64,
) -> dawsha_missions::state::Claim {
    s.claim(id, limits, now, &any_worker)
        .expect("claim runs")
        .expect("a task is claimable")
}

fn none(s: &mut MissionStore, id: &str, limits: &LimitStore, now: i64) -> bool {
    s.claim(id, limits, now, &any_worker)
        .expect("claim runs")
        .is_none()
}

fn approve(s: &mut MissionStore, id: &str, revision: i64) {
    s.approve(id, revision).expect("approval succeeds");
}

#[test]
fn rejects_duplicate_paths_even_when_the_case_differs() {
    let mut duplicate = task("a", "t", &[]);
    duplicate.paths = vec!["a.TS".into(), "a.ts".into()];
    assert!(validate_plan(&Plan {
        tasks: vec![duplicate],
        ..plan()
    })
    .is_err());
}

#[test]
fn rejects_a_plan_whose_serialized_size_is_past_the_cap() {
    let big: Vec<_> = (0..60)
        .map(|i| {
            let mut t = task(&format!("t{i}"), &format!("p{i}"), &[]);
            t.title = "y".repeat(15_000);
            t.tests = (0..50).map(|_| "z".repeat(15_000)).collect();
            t
        })
        .collect();
    let err = validate_plan(&Plan {
        constraints: "x".repeat(16_000),
        tasks: big,
        ..plan()
    })
    .unwrap_err();
    assert!(err.contains("too large"));
}

#[test]
fn rejects_cycles_and_unsafe_paths() {
    assert!(validate_plan(&Plan {
        tasks: vec![task("a", "a", &["b"]), task("b", "b", &["a"])],
        ..plan()
    })
    .is_err());
    for path in [
        "../x",
        "a/../x",
        "C:/x",
        ".git/config",
        ".env",
        "a\\b",
        "/tmp",
        "x/.env.local",
    ] {
        assert!(
            validate_plan(&Plan {
                tasks: vec![task("a", path, &[])],
                ..plan()
            })
            .is_err(),
            "{path} should be refused"
        );
    }
}

#[test]
fn invalidates_downstream_work_only() {
    let tasks = plan().tasks;
    assert_eq!(
        dawsha_missions::model::impacted(&tasks, &["a".to_string()]),
        ["a", "c"]
    );
}

#[test]
fn finishes_a_reapproved_plan_with_no_outstanding_work_and_retains_review_evidence() {
    let mut s = store();
    let one = Plan {
        tasks: plan().tasks[..1].to_vec(),
        ..plan()
    };
    let id = s.create(one.clone()).unwrap();
    approve(&mut s, &id, 0);
    let a = claim(&mut s, &id, &limits(10.0, 100), 100);
    s.checkpoint(&id, &a.token, &"a".repeat(40)).unwrap();
    s.finish(&id, &a.token, Outcome::Passed, 100, None, None)
        .unwrap();
    s.pause(&id).unwrap();
    let revision = s.read(&id).unwrap().revision;
    s.replan(
        &id,
        revision,
        Plan {
            reserve: 25,
            ..one.clone()
        },
    )
    .unwrap();
    let view = &s.list(&HashSet::new()).unwrap()[0];
    assert_eq!(view.tasks[0].state, "review");
    assert_eq!(
        view.tasks[0].checkpoint.as_deref(),
        Some("a".repeat(40).as_str())
    );
    let revision = s.read(&id).unwrap().revision;
    approve(&mut s, &id, revision);
    let review = claim(&mut s, &id, &limits(10.0, 101), 101);
    assert_ne!(review.worker.id, a.worker.id);
    s.finish(&id, &review.token, Outcome::Passed, 102, None, None)
        .unwrap();
    let revision = s.read(&id).unwrap().revision;
    s.replan(&id, revision, one).unwrap();
    let revision = s.read(&id).unwrap().revision;
    approve(&mut s, &id, revision);
    assert_eq!(s.read(&id).unwrap().status, MissionStatus::Complete);
}

#[test]
fn preserves_failed_reviews_on_replan_and_retains_feedback_across_handoff_and_quota() {
    let mut s = store();
    let one = Plan {
        tasks: plan().tasks[..1].to_vec(),
        retries: 0,
        ..plan()
    };
    let id = s.create(one.clone()).unwrap();
    approve(&mut s, &id, 0);
    let a = claim(&mut s, &id, &limits(10.0, 100), 100);
    s.checkpoint(&id, &a.token, &"a".repeat(40)).unwrap();
    s.finish(&id, &a.token, Outcome::Passed, 100, None, None)
        .unwrap();
    let review = claim(&mut s, &id, &limits(10.0, 101), 101);
    s.finish(
        &id,
        &review.token,
        Outcome::Failed,
        102,
        Some("Missing validation"),
        None,
    )
    .unwrap();
    let revision = s.read(&id).unwrap().revision;
    s.replan(&id, revision, one.clone()).unwrap();
    let revision = s.read(&id).unwrap().revision;
    approve(&mut s, &id, revision);
    let view = &s.list(&HashSet::new()).unwrap()[0];
    assert_eq!(view.tasks[0].state, "failed");
    assert_eq!(
        view.tasks[0].checkpoint.as_deref(),
        Some("a".repeat(40).as_str())
    );
    assert_eq!(s.read(&id).unwrap().status, MissionStatus::Paused);
    s.handoff(&id, "a", "two").unwrap();
    s.resume(&id).unwrap();
    let handoff = claim(&mut s, &id, &limits(10.0, 103), 103);
    assert_eq!(handoff.worker.id, "two");
    s.finish(
        &id,
        &handoff.token,
        Outcome::Quota,
        104,
        Some("Quota exhausted"),
        None,
    )
    .unwrap();
    assert_eq!(
        s.read(&id).unwrap().progress[0].feedback.as_deref(),
        Some("Missing validation")
    );
}

#[test]
fn requires_consent_to_switch_records_quota_exhaustion_and_keeps_the_checkpoint() {
    let mut s = store();
    let id = s
        .create(Plan {
            workers: vec![plan().workers[0].clone(), worker("other", "codex")],
            ..plan()
        })
        .unwrap();
    approve(&mut s, &id, 0);
    let mut codex = LimitStore::new();
    codex.insert("codex".into(), limits(10.0, 100).remove("claude").unwrap());
    assert!(none(&mut s, &id, &codex, 100));
    let a = claim(&mut s, &id, &limits(10.0, 100), 100);
    s.checkpoint(&id, &a.token, &"a".repeat(40)).unwrap();
    s.finish(&id, &a.token, Outcome::Quota, 101, None, None)
        .unwrap();
    let mut both = limits(10.0, 100);
    both.insert("codex".into(), codex["codex"].clone());
    assert!(none(&mut s, &id, &both, 102));
    s.handoff(&id, "a", "other").unwrap();
    let moved = claim(&mut s, &id, &codex, 102);
    assert_eq!(moved.worker.provider, "codex");
    assert_eq!(
        s.list(&HashSet::new()).unwrap()[0].tasks[0]
            .checkpoint
            .as_deref(),
        Some("a".repeat(40).as_str())
    );
}

#[test]
fn uses_an_approved_alternative_worker_for_implementation_and_independent_review() {
    let mut s = store();
    let id = s
        .create(Plan {
            allow_switch: Some(true),
            workers: vec![plan().workers[0].clone(), worker("other", "codex")],
            ..plan()
        })
        .unwrap();
    approve(&mut s, &id, 0);
    let mut codex = LimitStore::new();
    codex.insert("codex".into(), limits(10.0, 100).remove("claude").unwrap());
    let a = claim(&mut s, &id, &codex, 100);
    assert_eq!(a.worker.id, "other");
    s.finish(&id, &a.token, Outcome::Passed, 101, None, None)
        .unwrap();
    let review = claim(&mut s, &id, &limits(10.0, 102), 102);
    assert_eq!(review.phase, Phase::Review);
    assert_eq!(review.worker.id, "one");
}

#[test]
fn invalidates_only_changed_tasks_and_descendants_requires_reapproval_and_rejects_old_revisions() {
    let mut s = store();
    let id = s.create(plan()).unwrap();
    approve(&mut s, &id, 0);
    for _ in 0..4 {
        let c = claim(&mut s, &id, &limits(10.0, 100), 100);
        s.finish(&id, &c.token, Outcome::Passed, 101, None, None)
            .unwrap();
    }
    s.pause(&id).unwrap();
    let rev = s.read(&id).unwrap().revision;
    let mut next = plan();
    next.tasks[0] = task("a", "changed", &[]);
    s.replan(&id, rev, next.clone()).unwrap();
    assert_eq!(s.read(&id).unwrap().status, MissionStatus::Draft);
    let states: Vec<String> = s.list(&HashSet::new()).unwrap()[0]
        .tasks
        .iter()
        .map(|t| t.state.clone())
        .collect();
    assert_eq!(states, ["queued", "done", "queued"]);
    assert!(s.replan(&id, rev, next).is_err());
}

#[test]
fn keeps_ownership_across_connections_and_restart_until_explicit_recovery() {
    let dir = temp_folder("ownership");
    let path = dir.join("private.sqlite");
    let mut first = MissionStore::open(&path).unwrap();
    let id = first.create(plan()).unwrap();
    approve(&mut first, &id, 0);
    let mut second = MissionStore::open(&path).unwrap();
    let original = claim(&mut first, &id, &limits(10.0, 100), 100);
    assert!(none(&mut second, &id, &limits(10.0, 100), 100));
    drop(first);
    drop(second);
    let mut reopened = MissionStore::open(&path).unwrap();
    assert!(none(&mut reopened, &id, &limits(10.0, 100), 100));
    reopened.pause(&id).unwrap();
    reopened
        .checkpoint(&id, &original.token, &format!("{:0<40}", "abc1234"))
        .unwrap();
    assert_eq!(reopened.checkpoints(&id).unwrap().len(), 1);
    reopened.recover(&id, &original.token, 105).unwrap();
    assert!(reopened
        .finish(&id, &original.token, Outcome::Passed, 106, None, None)
        .is_err());
    assert!(none(&mut reopened, &id, &limits(10.0, 110), 110));
    reopened.resume(&id).unwrap();
    let retry = claim(&mut reopened, &id, &limits(10.0, 110), 110);
    assert_ne!(retry.token, original.token);
    reopened
        .finish(&id, &retry.token, Outcome::Failed, 120, None, None)
        .unwrap();
    let mission = reopened.read(&id).unwrap();
    assert_eq!(mission.progress[0].state, TaskState::Failed);
    assert_eq!(mission.status, MissionStatus::Paused);
    drop(reopened);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn requires_approval_locks_overlapping_paths_and_gates_downstream_work_on_independent_review() {
    let mut s = store();
    let id = s.create(plan()).unwrap();
    assert!(none(&mut s, &id, &limits(10.0, 100), 100));
    approve(&mut s, &id, 0);
    let a = claim(&mut s, &id, &limits(10.0, 100), 100);
    assert_eq!(a.task.id, "a");
    assert!(none(&mut s, &id, &limits(10.0, 100), 100));
    s.finish(&id, &a.token, Outcome::Passed, 100, None, None)
        .unwrap();
    assert!(s
        .finish(&id, &a.token, Outcome::Passed, 100, None, None)
        .is_err());
    let review = claim(&mut s, &id, &limits(10.0, 110), 110);
    assert_eq!(review.phase, Phase::Review);
    assert_ne!(review.worker.id, a.worker.id);
    s.finish(&id, &review.token, Outcome::Passed, 111, None, None)
        .unwrap();
    assert_eq!(claim(&mut s, &id, &limits(10.0, 120), 120).task.id, "b");
    assert_eq!(claim(&mut s, &id, &limits(10.0, 120), 120).task.id, "c");
}

#[test]
fn blocks_unknown_stale_or_insufficient_quota_and_shares_reservations_across_missions() {
    let mut s = store();
    let first = s.create(plan()).unwrap();
    let second = s
        .create(Plan {
            tasks: vec![task("d", "docs", &[])],
            ..plan()
        })
        .unwrap();
    approve(&mut s, &first, 0);
    approve(&mut s, &second, 0);
    assert!(none(&mut s, &first, &LimitStore::new(), 100));
    assert!(none(&mut s, &first, &limits(10.0, 100), 2_000_000));
    assert!(none(&mut s, &first, &limits(71.0, 100), 100));
    let _ = claim(&mut s, &first, &limits(70.0, 100), 100);
    assert!(none(&mut s, &second, &limits(70.0, 100), 100));
}

#[test]
fn keeps_a_crashed_review_in_review_and_pauses_without_feedback() {
    let mut s = store();
    let id = s
        .create(Plan {
            tasks: plan().tasks[..1].to_vec(),
            retries: 0,
            ..plan()
        })
        .unwrap();
    approve(&mut s, &id, 0);
    let work = claim(&mut s, &id, &limits(10.0, 100), 100);
    s.checkpoint(&id, &work.token, &"a".repeat(40)).unwrap();
    s.finish(&id, &work.token, Outcome::Passed, 100, None, None)
        .unwrap();
    let review = claim(&mut s, &id, &limits(10.0, 101), 101);
    s.finish(
        &id,
        &review.token,
        Outcome::Unavailable,
        102,
        Some("Reviewer unavailable"),
        None,
    )
    .unwrap();
    let view = &s.list(&HashSet::new()).unwrap()[0];
    assert_eq!(view.tasks[0].state, "review");
    assert_eq!(
        view.tasks[0].checkpoint.as_deref(),
        Some("a".repeat(40).as_str())
    );
    let mission = s.read(&id).unwrap();
    assert_eq!(mission.status, MissionStatus::Paused);
    assert!(mission.progress[0].feedback.is_none());
}

#[test]
fn does_not_spend_a_work_attempt_when_the_worker_could_not_run() {
    let mut s = store();
    let id = s.create(plan()).unwrap();
    approve(&mut s, &id, 0);
    let a = claim(&mut s, &id, &limits(10.0, 100), 100);
    s.finish(
        &id,
        &a.token,
        Outcome::Unavailable,
        101,
        Some("Worker unavailable"),
        None,
    )
    .unwrap();
    let progress = &s.read(&id).unwrap().progress[0];
    assert_eq!((progress.state, progress.attempts), (TaskState::Queued, 0));
}

#[test]
fn puts_an_interrupted_review_back_in_review_not_back_to_work() {
    let mut s = store();
    let id = s
        .create(Plan {
            tasks: plan().tasks[..1].to_vec(),
            retries: 0,
            ..plan()
        })
        .unwrap();
    approve(&mut s, &id, 0);
    let work = claim(&mut s, &id, &limits(10.0, 100), 100);
    s.checkpoint(&id, &work.token, &"a".repeat(40)).unwrap();
    s.finish(&id, &work.token, Outcome::Passed, 100, None, None)
        .unwrap();
    let review = claim(&mut s, &id, &limits(10.0, 101), 101);
    s.pause(&id).unwrap();
    s.recover(&id, &review.token, 103).unwrap();
    assert_eq!(s.list(&HashSet::new()).unwrap()[0].tasks[0].state, "review");
}
