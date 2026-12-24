//! The mission engine: dispatches runnable tasks to workers on threads, runs the verification gate, and applies the commands the window sends.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::dispatch::Outcome;
use crate::model::{MissionTask, VerifyStatus, Worker};
use crate::provider::WorkerCall;
use crate::quota::LimitStore;
use crate::runner::{run_mission_task, MissionRun, RunResult};
use crate::state::{Claim, MissionStatus, Phase, TaskState};
use crate::store::{now_ms, MissionStore};
use crate::verify::{sweep_verify_dirs, VerifyInput, VerifyResult};
use crate::view::MissionView;

/// The preset instructions and model a worker may use for a task in a phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permission {
    pub instructions: String,
    pub model: String,
}

/// Decides whether a worker may take a task in a phase. `None` means it may not.
pub trait Permit: Send + Sync {
    fn permit(&self, worker: &Worker, task: &MissionTask, phase: Phase) -> Option<Permission>;
}

/// Runs one task attempt and reports the result.
pub trait Executor: Send + Sync {
    fn execute(&self, job: &MissionRun) -> RunResult;
}

/// Runs the verification command for a checkpoint.
pub trait Verifier: Send + Sync {
    fn verify(&self, input: &VerifyInput) -> VerifyResult;
}

/// The executor the app uses: the runner against a worker CLI.
pub struct RunnerExecutor {
    pub provider: Arc<dyn WorkerCall>,
}

impl Executor for RunnerExecutor {
    fn execute(&self, job: &MissionRun) -> RunResult {
        run_mission_task(job, self.provider.as_ref())
    }
}

/// The verifier the app uses: a throwaway checkout and the real command.
pub struct ShellVerifier;

impl Verifier for ShellVerifier {
    fn verify(&self, input: &VerifyInput) -> VerifyResult {
        crate::verify::run_verification(input)
    }
}

/// Commands the window may send to a mission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Approve,
    Pause,
    Resume,
    Cancel {
        task: Option<String>,
    },
    /// End the mission for good, stopping its workers.
    Abort,
    Recover {
        task: String,
    },
    Retry {
        task: String,
    },
    Handoff {
        task: String,
        worker: String,
    },
}

/// Shared state behind the engine handle; background runs hold a clone of it.
pub(crate) struct Inner {
    pub store: Mutex<MissionStore>,
    pub root_dir: PathBuf,
    pub limits: Box<dyn Fn() -> LimitStore + Send + Sync>,
    pub permit: Arc<dyn Permit>,
    pub executor: Arc<dyn Executor>,
    pub verifier: Arc<dyn Verifier>,
    pub active: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub waiting: Mutex<HashMap<String, String>>,
    pub dispatch_lock: Mutex<()>,
    pub closed: AtomicBool,
    pub finished: AtomicU64,
}

/// Owns the store, the running workers and the dispatch loop for every mission.
pub struct MissionEngine {
    pub(crate) inner: Arc<Inner>,
}

const WAIT_FOR_CAPACITY: &str = "Waiting for fresh quota, an eligible worker or a free path. Check the reserve and reviewer permissions.";
const DISPATCH_RETRY: &str = "Unable to dispatch. Checking again in 30 seconds.";

impl MissionEngine {
    /// Starts the engine. Missions that were running when the app stopped are paused so no worktree is attached twice.
    pub fn new(
        mut store: MissionStore,
        root_dir: PathBuf,
        limits: Box<dyn Fn() -> LimitStore + Send + Sync>,
        permit: Arc<dyn Permit>,
        executor: Arc<dyn Executor>,
        verifier: Arc<dyn Verifier>,
    ) -> Result<Self, String> {
        let missions = store.list(&HashSet::new())?;
        let mut repos: Vec<PathBuf> = Vec::new();
        for m in &missions {
            if m.status == "running" && m.tasks.iter().any(|t| t.active) {
                store.pause(&m.id)?;
            }
            for repo in m.plan.bases.iter().flat_map(|b| b.keys()) {
                let path = PathBuf::from(repo);
                if !repos.contains(&path) {
                    repos.push(path);
                }
            }
        }
        sweep_verify_dirs(&root_dir, &repos);
        let inner = Arc::new(Inner {
            store: Mutex::new(store),
            root_dir,
            limits,
            permit,
            executor,
            verifier,
            active: Mutex::new(HashMap::new()),
            waiting: Mutex::new(HashMap::new()),
            dispatch_lock: Mutex::new(()),
            closed: AtomicBool::new(false),
            finished: AtomicU64::new(0),
        });
        let engine = MissionEngine { inner };
        engine.request();
        Ok(engine)
    }

    /// Every mission with the engine's live waiting notes filled in.
    pub fn list(&self) -> Result<Vec<MissionView>, String> {
        let live: HashSet<String> = self
            .inner
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect();
        let mut views = self
            .inner
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .list(&live)?;
        let waiting = self.inner.waiting.lock().unwrap_or_else(|e| e.into_inner());
        for view in &mut views {
            if view.status == "running" {
                view.waiting = waiting.get(&view.id).cloned();
            }
        }
        Ok(views)
    }

    /// Applies a command from the window. The revision must be the one the person saw.
    pub fn command(&self, id: &str, revision: i64, command: Command) -> Result<(), String> {
        let m = self
            .inner
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .read(id)?;
        // A running mission moves on while the question is open; ending it does not depend on where it got to.
        if m.revision != revision && command != Command::Abort {
            return Err("Mission changed. Refresh and try again.".into());
        }
        let task_state = |task: &str| m.progress.iter().find(|p| p.id == task);
        match command {
            Command::Approve => self.with_store(|s| s.approve(id, revision))?,
            Command::Pause => self.with_store(|s| s.pause(id))?,
            Command::Resume => {
                let active = self
                    .inner
                    .active
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                if m.progress.iter().any(|p| {
                    p.claim
                        .as_ref()
                        .is_some_and(|c| !active.contains_key(&c.token))
                }) {
                    return Err("Recover interrupted tasks first.".into());
                }
                if m.progress.iter().any(|p| {
                    p.claim
                        .as_ref()
                        .and_then(|c| active.get(&c.token))
                        .is_some_and(|f| f.load(Ordering::Relaxed))
                }) {
                    return Err("Wait for workers to stop.".into());
                }
                self.with_store(|s| s.resume(id))?;
            }
            Command::Cancel { task } => self.cancel(id, &m, task.as_deref())?,
            Command::Abort => self.abort(id)?,
            Command::Recover { task } => {
                let token =
                    task_state(&task).and_then(|p| p.claim.as_ref().map(|c| c.token.clone()));
                let active = self
                    .inner
                    .active
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains_key(token.as_deref().unwrap_or(""));
                match token {
                    Some(token) if !active => {
                        self.with_store(|s| s.recover(id, &token, now_ms()))?
                    }
                    _ => return Err("Select an interrupted task.".into()),
                }
            }
            Command::Retry { task } => self.with_store(|s| s.retry(id, &task))?,
            Command::Handoff { task, worker } => {
                let definition = m.plan.tasks.iter().find(|t| t.id == task);
                let member = m.plan.workers.iter().find(|w| w.id == worker);
                let phase = match task_state(&task).map(|p| p.state) {
                    Some(TaskState::Review) => Phase::Review,
                    _ => Phase::Work,
                };
                let permitted = match (definition, member) {
                    (Some(d), Some(w)) => self.inner.permit.permit(w, d, phase).is_some(),
                    _ => false,
                };
                if !permitted {
                    return Err(
                        "Choose an eligible worker with permission to perform this task.".into(),
                    );
                }
                self.with_store(|s| s.handoff(id, &task, &worker))?;
            }
        }
        self.request();
        Ok(())
    }

    fn cancel(
        &self,
        id: &str,
        m: &crate::state::Mission,
        task: Option<&str>,
    ) -> Result<(), String> {
        let chosen: Vec<&crate::state::Progress> = match task {
            Some(t) => {
                let row = m.progress.iter().find(|p| p.id == t);
                match row {
                    Some(p) if p.claim.is_some() => vec![p],
                    _ => return Err("Choose a running worker.".into()),
                }
            }
            None => m.progress.iter().collect(),
        };
        if m.status == MissionStatus::Running {
            self.with_store(|s| s.pause(id))?;
        }
        let active = self.inner.active.lock().unwrap_or_else(|e| e.into_inner());
        for p in chosen {
            if let Some(flag) = p.claim.as_ref().and_then(|c| active.get(&c.token)) {
                flag.store(true, Ordering::Relaxed);
            }
        }
        Ok(())
    }

    fn abort(&self, id: &str) -> Result<(), String> {
        // Holding the dispatch turn: no claim of this mission is made or started while it ends.
        let _turn = self
            .inner
            .dispatch_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tokens = self.with_store(|s| s.abort(id, now_ms()))?;
        let active = self.inner.active.lock().unwrap_or_else(|e| e.into_inner());
        for token in tokens {
            if let Some(flag) = active.get(&token) {
                flag.store(true, Ordering::Relaxed);
            }
        }
        Ok(())
    }

    fn with_store<T>(
        &self,
        action: impl FnOnce(&mut MissionStore) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut store = self.inner.store.lock().unwrap_or_else(|e| e.into_inner());
        action(&mut store)
    }

    /// Re-checks every running mission for work. The window calls this on a 30-second timer and after every command.
    pub fn tick(&self) {
        self.request();
    }

    fn request(&self) {
        dispatch(&self.inner);
    }

    /// How many workers have ended, so a window can read again only when one did.
    pub fn finished_workers(&self) -> u64 {
        self.inner.finished.load(Ordering::Relaxed)
    }

    /// Stops every running worker and refuses new work.
    pub fn close(&self) {
        self.inner.closed.store(true, Ordering::Relaxed);
        for flag in self
            .inner
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
        {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

fn dispatch(inner: &Arc<Inner>) {
    let _turn = inner
        .dispatch_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if inner.closed.load(Ordering::Relaxed) {
        return;
    }
    let running: Vec<(String, usize)> = match inner
        .store
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .list(&HashSet::new())
    {
        Ok(views) => views
            .into_iter()
            .filter(|m| m.status == "running")
            .map(|m| (m.id, usize::try_from(m.plan.parallel).unwrap_or(0)))
            .collect(),
        Err(_) => return,
    };
    if running.is_empty() {
        return;
    }
    let limits = (inner.limits)();
    for (id, parallel) in running {
        inner
            .waiting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        for _ in 0..parallel {
            let eligible =
                |w: &Worker, t: &MissionTask, ph: Phase| inner.permit.permit(w, t, ph).is_some();
            let claimed = inner.store.lock().unwrap_or_else(|e| e.into_inner()).claim(
                &id,
                &limits,
                now_ms(),
                &eligible,
            );
            match claimed {
                Err(_) => {
                    mark_waiting_all(inner, DISPATCH_RETRY);
                    return;
                }
                Ok(None) => {
                    let busy = inner
                        .store
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .read(&id)
                        .map(|m| m.progress.iter().any(|p| p.claim.is_some()))
                        .unwrap_or(false);
                    if !busy {
                        inner
                            .waiting
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(id.clone(), WAIT_FOR_CAPACITY.into());
                    }
                    break;
                }
                Ok(Some(claim)) => start(inner, &id, claim),
            }
        }
    }
}

fn mark_waiting_all(inner: &Arc<Inner>, note: &str) {
    let ids: Vec<String> = inner
        .store
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .list(&HashSet::new())
        .map(|views| {
            views
                .into_iter()
                .filter(|m| m.status == "running")
                .map(|m| m.id)
                .collect()
        })
        .unwrap_or_default();
    let mut waiting = inner.waiting.lock().unwrap_or_else(|e| e.into_inner());
    for id in ids {
        waiting.insert(id, note.into());
    }
}

fn start(inner: &Arc<Inner>, id: &str, claim: Claim) {
    let flag = Arc::new(AtomicBool::new(false));
    inner
        .active
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(claim.token.clone(), flag.clone());
    let worker_inner = inner.clone();
    let mission = id.to_string();
    thread::spawn(move || {
        let token = claim.token.clone();
        run(&worker_inner, &mission, claim, &flag);
        worker_inner
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&token);
        dispatch(&worker_inner);
        worker_inner.finished.fetch_add(1, Ordering::Relaxed);
    });
}

fn ancestors_of(tasks: &[MissionTask], task: &MissionTask) -> HashSet<String> {
    let mut seen: Vec<String> = task.needs.clone();
    let mut i = 0;
    while i < seen.len() {
        let dep = seen[i].clone();
        if let Some(d) = tasks.iter().find(|t| t.id == dep) {
            for ancestor in &d.needs {
                if !seen.contains(ancestor) {
                    seen.push(ancestor.clone());
                }
            }
        }
        i += 1;
    }
    seen.into_iter().collect()
}

fn run(inner: &Arc<Inner>, id: &str, claim: Claim, cancel: &Arc<AtomicBool>) {
    if attempt(inner, id, &claim, cancel).is_ok() || inner.closed.load(Ordering::Relaxed) {
        return;
    }
    let mut store = inner.store.lock().unwrap_or_else(|e| e.into_inner());
    if cancel.load(Ordering::Relaxed) {
        let _ = store.recover(id, &claim.token, now_ms());
    } else {
        let note =
            "Worker could not start. Check the CLI installation and repository, then resume.";
        let _ = store.finish(
            id,
            &claim.token,
            Outcome::Unavailable,
            now_ms(),
            Some(note),
            None,
        );
    }
}

fn attempt(
    inner: &Arc<Inner>,
    id: &str,
    claim: &Claim,
    cancel: &Arc<AtomicBool>,
) -> Result<(), String> {
    let m = inner
        .store
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .read(id)?;
    let task = &claim.task;
    let progress = m
        .progress
        .iter()
        .find(|p| p.id == task.id)
        .ok_or("Missing approved context.")?;
    let member = inner.permit.permit(&claim.worker, task, claim.phase);
    let base = m
        .plan
        .bases
        .as_ref()
        .and_then(|b| b.get(&task.repo))
        .cloned();
    let (Some(member), Some(base)) = (member, base) else {
        return Err("Missing approved context.".into());
    };
    let ancestors = ancestors_of(&m.plan.tasks, task);
    let dependencies: Vec<String> = m
        .progress
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            m.plan.tasks.get(*i).is_some_and(|t| t.repo == task.repo) && ancestors.contains(&p.id)
        })
        .filter_map(|(_, p)| p.checkpoint.clone())
        .collect();
    let job = MissionRun {
        root_dir: inner.root_dir.clone(),
        mission_id: id.to_string(),
        token: claim.token.clone(),
        task: task.clone(),
        phase: claim.phase,
        worker: Worker {
            id: claim.worker.id.clone(),
            provider: claim.worker.provider.clone(),
            model: Some(member.model),
        },
        instructions: member.instructions,
        feedback: progress.feedback.clone(),
        constraints: m.plan.constraints.clone(),
        base,
        checkpoint: progress.checkpoint.clone(),
        dependencies,
        cancel: cancel.clone(),
    };
    let result = inner.executor.execute(&job);
    if inner.closed.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut store = inner.store.lock().unwrap_or_else(|e| e.into_inner());
    if cancel.load(Ordering::Relaxed) {
        store.recover(id, &claim.token, now_ms())?;
        return Ok(());
    }
    if let (Some(sha), Phase::Work) = (&result.sha, claim.phase) {
        store.checkpoint(id, &claim.token, sha)?;
    }
    if claim.phase == Phase::Work && result.outcome == Outcome::Passed && result.sha.is_none() {
        return Err("Missing checkpoint.".into());
    }
    let gated = match (&result.sha, &task.verify_command) {
        (Some(sha), Some(command))
            if claim.phase == Phase::Work && result.outcome == Outcome::Passed =>
        {
            drop(store);
            let gate = gate(inner, id, &claim.token, &task.repo, sha, command, cancel)?;
            store = inner.store.lock().unwrap_or_else(|e| e.into_inner());
            gate
        }
        _ => None,
    };
    if inner.closed.load(Ordering::Relaxed) {
        return Ok(());
    }
    if cancel.load(Ordering::Relaxed) {
        store.recover(id, &claim.token, now_ms())?;
        return Ok(());
    }
    let (outcome, summary) = gated.unwrap_or((result.outcome, result.summary));
    store.finish(
        id,
        &claim.token,
        outcome,
        now_ms(),
        Some(&summary),
        result.branch.as_deref(),
    )
}

/// Runs the task's verification command on the checkpoint. A failed gate sends the task back to the worker; a gate that could not run pauses the mission.
fn gate(
    inner: &Arc<Inner>,
    id: &str,
    token: &str,
    repo: &str,
    sha: &str,
    command: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<(Outcome, String)>, String> {
    let with = |f: &dyn Fn(&mut MissionStore) -> Result<(), String>| {
        f(&mut inner.store.lock().unwrap_or_else(|e| e.into_inner()))
    };
    with(&|s| s.verification(id, token, VerifyStatus::Pending, ""))?;
    let input = VerifyInput {
        repo: PathBuf::from(repo),
        sha: sha.to_string(),
        command: command.to_string(),
        root_dir: inner.root_dir.clone(),
        timeout: None,
        cancel: Some(cancel.clone()),
    };
    let verdict = inner.verifier.verify(&input);
    if inner.closed.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    with(&|s| s.verification(id, token, verdict.status, &verdict.output))?;
    Ok(Some(match verdict.status {
        VerifyStatus::Passed => (
            Outcome::Passed,
            "Checkpoint saved. Verification command passed. Awaiting independent review.".into(),
        ),
        VerifyStatus::Failed => (
            Outcome::Failed,
            "Verification command failed. The worker will see the output on its next attempt."
                .into(),
        ),
        _ => (
            Outcome::Unavailable,
            "Verification could not run. Check the project, then resume.".into(),
        ),
    }))
}
