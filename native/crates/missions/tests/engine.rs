//! The engine dispatches tasks to workers, passes ancestry and feedback along, gates checkpoints with verification, and obeys stop and recovery commands.

mod common;

use common::{live_limits as limits_for, plan, task, temp_folder, wait_until, worker};
use dawsha_missions::dispatch::Outcome;
use dawsha_missions::engine::{Command, Executor, MissionEngine, Permission, Permit, Verifier};
use dawsha_missions::model::{MissionTask, Plan, VerifyStatus, Worker};
use dawsha_missions::quota::LimitStore;
use dawsha_missions::runner::{MissionRun, RunResult};
use dawsha_missions::state::Phase;
use dawsha_missions::store::{now_ms, MissionStore};
use dawsha_missions::verify::{VerifyInput, VerifyResult};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(10);

struct Allow;

impl Permit for Allow {
    fn permit(&self, _: &Worker, _: &MissionTask, _: Phase) -> Option<Permission> {
        Some(Permission {
            instructions: "Do work".into(),
            model: String::new(),
        })
    }
}

struct Deny;

impl Permit for Deny {
    fn permit(&self, _: &Worker, _: &MissionTask, _: Phase) -> Option<Permission> {
        None
    }
}

struct Script<F: Fn(&MissionRun) -> RunResult + Send + Sync>(F);

impl<F: Fn(&MissionRun) -> RunResult + Send + Sync> Executor for Script<F> {
    fn execute(&self, job: &MissionRun) -> RunResult {
        (self.0)(job)
    }
}

struct Checks(Box<dyn Fn(&VerifyInput) -> VerifyResult + Send + Sync>);

impl Verifier for Checks {
    fn verify(&self, input: &VerifyInput) -> VerifyResult {
        (self.0)(input)
    }
}

fn fresh_limits() -> Box<dyn Fn() -> LimitStore + Send + Sync> {
    Box::new(|| limits_for(10.0, now_ms()))
}

fn passed(sha: &str) -> RunResult {
    RunResult {
        outcome: Outcome::Passed,
        sha: Some(sha.into()),
        summary: "ok".into(),
        branch: Some("mission/m/a-t".into()),
    }
}

fn engine_with(
    store: MissionStore,
    permit: Arc<dyn Permit>,
    executor: Arc<dyn Executor>,
    verifier: Arc<dyn Verifier>,
) -> MissionEngine {
    MissionEngine::new(
        store,
        temp_folder("engine-root"),
        fresh_limits(),
        permit,
        executor,
        verifier,
    )
    .expect("engine starts")
}

fn no_verify() -> Arc<dyn Verifier> {
    Arc::new(Checks(Box::new(|_| panic!("no gate expected"))))
}

fn sample() -> Plan {
    let base = plan().tasks[0].clone();
    Plan {
        title: "Offline".into(),
        constraints: "No tools".into(),
        tasks: vec![MissionTask {
            id: "a".into(),
            title: "Update file".into(),
            milestone: "One".into(),
            paths: vec!["a.ts".into()],
            tests: vec!["Inspect diff".into()],
            minutes: 1,
            quota: 1,
            ..base
        }],
        workers: vec![worker("one", "claude"), worker("two", "claude")],
        bases: Some([("/repo".to_string(), "b".repeat(40))].into()),
        reserve: 10,
        retries: 0,
        parallel: 1,
        autonomy: dawsha_missions::model::Autonomy::Continuous,
        allow_switch: None,
    }
}

#[test]
fn passes_same_repository_ancestors_through_dependencies_and_supplies_rejected_review_feedback() {
    let mut store = MissionStore::open_in_memory().unwrap();
    let t = sample().tasks[0].clone();
    let mut p = sample();
    p.bases
        .as_mut()
        .unwrap()
        .insert("/other".into(), "c".repeat(40));
    p.retries = 1;
    p.tasks = vec![
        t.clone(),
        MissionTask {
            id: "b".into(),
            repo: "/other".into(),
            needs: vec!["a".into()],
            ..t.clone()
        },
        MissionTask {
            id: "c".into(),
            needs: vec!["b".into()],
            ..t.clone()
        },
    ];
    let id = store.create(p).unwrap();
    let seen: Arc<Mutex<Vec<MissionRun>>> = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let executor = Script(move |job: &MissionRun| {
        let count = {
            let mut jobs = log.lock().unwrap();
            jobs.push(job.clone());
            jobs.len()
        };
        if count == 6 {
            return RunResult {
                outcome: Outcome::Failed,
                sha: None,
                summary: "Missing heading".into(),
                branch: None,
            };
        }
        passed(&job.task.id.repeat(40))
    });
    let engine = engine_with(store, Arc::new(Allow), Arc::new(executor), no_verify());
    engine.command(&id, 0, Command::Approve).unwrap();
    assert!(wait_until(WAIT, || engine.list().unwrap()[0].status == "complete"));
    let jobs = seen.lock().unwrap().clone();
    assert_eq!(jobs[4].dependencies, ["a".repeat(40)]);
    assert_eq!(jobs[6].checkpoint.as_deref(), Some("c".repeat(40).as_str()));
    assert_eq!(jobs[6].feedback.as_deref(), Some("Missing heading"));
    engine.close();
}

#[test]
fn stops_only_the_selected_worker_and_allows_other_claims_to_drain() {
    let mut store = MissionStore::open_in_memory().unwrap();
    let t = sample().tasks[0].clone();
    let mut p = sample();
    p.parallel = 2;
    p.tasks = vec![
        t.clone(),
        MissionTask {
            id: "b".into(),
            paths: vec!["b.ts".into()],
            ..t.clone()
        },
    ];
    let id = store.create(p).unwrap();
    type Flags = Arc<Mutex<Vec<(String, Arc<AtomicBool>)>>>;
    let flags: Flags = Arc::new(Mutex::new(vec![]));
    let release = Arc::new(AtomicBool::new(false));
    let (log, gate) = (flags.clone(), release.clone());
    let executor = Script(move |job: &MissionRun| {
        log.lock()
            .unwrap()
            .push((job.task.id.clone(), job.cancel.clone()));
        while !gate.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        passed(&"d".repeat(40))
    });
    let engine = engine_with(store, Arc::new(Allow), Arc::new(executor), no_verify());
    engine.command(&id, 0, Command::Approve).unwrap();
    assert!(wait_until(WAIT, || flags.lock().unwrap().len() == 2));
    let revision = engine.list().unwrap()[0].revision;
    engine
        .command(
            &id,
            revision,
            Command::Cancel {
                task: Some("b".into()),
            },
        )
        .unwrap();
    let snapshot = flags.lock().unwrap().clone();
    let flag = |name: &str| {
        snapshot
            .iter()
            .find(|(t, _)| t == name)
            .map(|(_, f)| f.load(Ordering::SeqCst))
            .unwrap()
    };
    assert!(flag("b"));
    assert!(!flag("a"));
    release.store(true, Ordering::SeqCst);
    assert!(wait_until(WAIT, || engine.list().unwrap()[0].tasks[0]
        .state
        == "review"));
    engine.close();
}

#[test]
fn cannot_resume_a_cancelled_claim_while_the_provider_is_still_exiting() {
    let store = MissionStore::open_in_memory().unwrap();
    let mut store = store;
    let id = store.create(sample()).unwrap();
    let release = Arc::new(AtomicBool::new(false));
    let gate = release.clone();
    let executor = Script(move |_: &MissionRun| {
        while !gate.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        passed(&"c".repeat(40))
    });
    let engine = engine_with(store, Arc::new(Allow), Arc::new(executor), no_verify());
    engine.command(&id, 0, Command::Approve).unwrap();
    assert!(wait_until(WAIT, || engine.list().unwrap()[0].tasks[0].active));
    let revision = engine.list().unwrap()[0].revision;
    engine
        .command(&id, revision, Command::Cancel { task: None })
        .unwrap();
    let revision = engine.list().unwrap()[0].revision;
    assert!(engine.command(&id, revision, Command::Resume).is_err());
    release.store(true, Ordering::SeqCst);
    assert!(wait_until(WAIT, || !engine.list().unwrap()[0].tasks[0].active));
    assert!(engine.list().unwrap()[0].tasks[0].checkpoint.is_none());
    engine.close();
}

#[test]
fn executes_after_approval_passes_the_checkpoint_to_a_distinct_reviewer_and_rejects_stale_commands()
{
    let store = MissionStore::open_in_memory().unwrap();
    let mut store = store;
    let id = store.create(sample()).unwrap();
    let sha = "a".repeat(40);
    let calls: Arc<Mutex<Vec<MissionRun>>> = Arc::new(Mutex::new(vec![]));
    let log = calls.clone();
    let shared = sha.clone();
    let executor = Script(move |job: &MissionRun| {
        log.lock().unwrap().push(job.clone());
        RunResult {
            outcome: Outcome::Passed,
            sha: Some(shared.clone()),
            summary: "ok".into(),
            branch: None,
        }
    });
    let engine = engine_with(store, Arc::new(Allow), Arc::new(executor), no_verify());
    assert!(calls.lock().unwrap().is_empty());
    engine.command(&id, 0, Command::Approve).unwrap();
    assert!(engine.command(&id, 0, Command::Pause).is_err());
    assert!(wait_until(WAIT, || engine.list().unwrap()[0].status == "complete"));
    let jobs = calls.lock().unwrap().clone();
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[1].checkpoint.as_deref(), Some(sha.as_str()));
    assert_eq!(jobs[1].phase, Phase::Review);
    assert_eq!(jobs[1].worker.id, "two");
    engine.close();
}

#[test]
fn holds_a_crashed_worker_until_recovery_and_never_launches_a_revoked_worker() {
    let mut store = MissionStore::open_in_memory().unwrap();
    let id = store.create(sample()).unwrap();
    store.approve(&id, 0).unwrap();
    let claimed = store
        .claim(&id, &limits_for(10.0, now_ms()), now_ms(), &|_, _, _| true)
        .unwrap();
    assert!(claimed.is_some());
    let calls = Arc::new(Mutex::new(0usize));
    let counter = calls.clone();
    let executor = Script(move |_: &MissionRun| {
        *counter.lock().unwrap() += 1;
        passed(&"e".repeat(40))
    });
    let engine = engine_with(store, Arc::new(Deny), Arc::new(executor), no_verify());
    let orphan = engine.list().unwrap()[0].clone();
    assert_eq!(orphan.status, "paused");
    assert!(orphan.tasks[0].orphaned);
    engine
        .command(&id, orphan.revision, Command::Recover { task: "a".into() })
        .unwrap();
    let revision = engine.list().unwrap()[0].revision;
    engine
        .command(&id, revision, Command::Retry { task: "a".into() })
        .unwrap();
    let revision = engine.list().unwrap()[0].revision;
    engine.command(&id, revision, Command::Resume).unwrap();
    assert!(wait_until(WAIT, || engine.list().unwrap()[0]
        .waiting
        .is_some()));
    assert_eq!(*calls.lock().unwrap(), 0);
    engine.close();
}

fn gated_plan(command: Option<&str>) -> Plan {
    let mut p = sample();
    p.tasks[0].verify_command = command.map(str::to_string);
    p.retries = 1;
    p
}

fn gate_run(
    verdict: VerifyResult,
    command: Option<&str>,
) -> (MissionEngine, String, Arc<Mutex<Vec<MissionRun>>>) {
    let mut store = MissionStore::open_in_memory().unwrap();
    let id = store.create(gated_plan(command)).unwrap();
    let seen: Arc<Mutex<Vec<MissionRun>>> = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let executor = Script(move |job: &MissionRun| {
        log.lock().unwrap().push(job.clone());
        let sha = job.checkpoint.clone().unwrap_or_else(|| "c".repeat(40));
        if job.phase == Phase::Work {
            passed(&"c".repeat(40))
        } else {
            passed(&sha)
        }
    });
    let verdict = Mutex::new(Some(verdict));
    let verifier = Checks(Box::new(move |_| {
        verdict.lock().unwrap().take().unwrap_or(VerifyResult {
            status: VerifyStatus::Passed,
            output: String::new(),
        })
    }));
    let engine = engine_with(
        store,
        Arc::new(Allow),
        Arc::new(executor),
        Arc::new(verifier),
    );
    engine.command(&id, 0, Command::Approve).unwrap();
    (engine, id, seen)
}

#[test]
fn sends_a_passing_checkpoint_on_to_review() {
    let (engine, _, _) = gate_run(
        VerifyResult {
            status: VerifyStatus::Passed,
            output: String::new(),
        },
        Some("npm test"),
    );
    assert!(wait_until(WAIT, || engine.list().unwrap()[0].status == "complete"));
    let view = &engine.list().unwrap()[0].tasks[0];
    assert_eq!(
        (view.state.as_str(), view.verify_status),
        ("done", Some(VerifyStatus::Passed))
    );
    engine.close();
}

#[test]
fn returns_a_failing_checkpoint_to_the_worker_with_the_output_as_feedback() {
    let (engine, _, seen) = gate_run(
        VerifyResult {
            status: VerifyStatus::Failed,
            output: "expected 1 got 2".into(),
        },
        Some("npm test"),
    );
    assert!(wait_until(WAIT, || seen.lock().unwrap().len() >= 2));
    let jobs = seen.lock().unwrap().clone();
    assert_eq!(jobs[1].phase, Phase::Work);
    assert_eq!(jobs[1].checkpoint.as_deref(), Some("c".repeat(40).as_str()));
    assert!(jobs[1]
        .feedback
        .as_deref()
        .unwrap_or("")
        .contains("expected 1 got 2"));
    engine.close();
}

#[test]
fn pauses_without_judging_when_the_gate_cannot_run() {
    let (engine, _, _) = gate_run(
        VerifyResult {
            status: VerifyStatus::Error,
            output: "no checkout".into(),
        },
        Some("npm test"),
    );
    assert!(wait_until(WAIT, || engine.list().unwrap()[0].status == "paused"));
    let view = &engine.list().unwrap()[0].tasks[0];
    assert_eq!(
        (view.state.as_str(), view.verify_status, view.attempts),
        ("queued", Some(VerifyStatus::Error), 0)
    );
    engine.close();
}

#[test]
fn does_not_run_a_gate_for_tasks_without_a_command() {
    let calls = Arc::new(Mutex::new(0usize));
    let counter = calls.clone();
    let verifier = Checks(Box::new(move |_| {
        *counter.lock().unwrap() += 1;
        VerifyResult {
            status: VerifyStatus::Passed,
            output: String::new(),
        }
    }));
    let mut store = MissionStore::open_in_memory().unwrap();
    let id = store.create(gated_plan(None)).unwrap();
    let executor = Script(|_: &MissionRun| passed(&"c".repeat(40)));
    let engine = engine_with(
        store,
        Arc::new(Allow),
        Arc::new(executor),
        Arc::new(verifier),
    );
    engine.command(&id, 0, Command::Approve).unwrap();
    assert!(wait_until(WAIT, || engine.list().unwrap()[0].status == "complete"));
    assert_eq!(*calls.lock().unwrap(), 0);
    engine.close();
}

#[test]
fn a_handle_lists_missions_and_unused_helpers_keep_their_types() {
    let store = MissionStore::open_in_memory().unwrap();
    let engine = engine_with(
        store,
        Arc::new(Deny),
        Arc::new(Script(|_: &MissionRun| passed(&"f".repeat(40)))),
        no_verify(),
    );
    assert!(engine.list().unwrap().is_empty());
    let _ = (
        PathBuf::new(),
        HashSet::<String>::new(),
        Permission {
            instructions: String::new(),
            model: String::new(),
        },
        worker("x", "codex"),
        Some(LimitStore::new()).is_some(),
    );
    let _ = task("z", "z", &[]);
    engine.close();
}
