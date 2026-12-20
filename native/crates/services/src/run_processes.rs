//! Owns the dedicated run processes: starts them with piped output, bounds their logs, and stops whole trees (main/runCommands/processes.ts).

use std::io::Read;
use std::process::Child;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::{ServiceError, ServiceResult};
use crate::run_commands::{RunCommand, RunTarget};
use crate::run_launch::{kill_run_tree, launch_command, prepare_run_command};
use crate::utf8_stream::Utf8Stream;

pub const MAX_OUTPUT_CHARS: usize = 200_000;
const MAX_ACTIVE: usize = 8;
const MAX_RETAINED: usize = 24;
const PUBLISH_DELAY: Duration = Duration::from_millis(60);
const STOP_FAILED_NOTE: &str = "\nCould not stop this run. Try Stop again.\n";

/// Where a run is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    Running,
    Stopping,
    Stopped,
    Exited,
    Failed,
}

impl RunStatus {
    /// True while the run's process may still be alive.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Running | Self::Stopping)
    }
}

/// A copy of one run's state for the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSnapshot {
    pub id: String,
    pub command_id: String,
    pub name: String,
    pub project_id: String,
    pub folder: String,
    pub cwd: String,
    pub display: String,
    pub status: RunStatus,
    pub output: String,
    pub exit_code: Option<i32>,
    pub started_at: u64,
}

/// The facts the port scanner needs about a live run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortRoot {
    pub pid: u32,
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub output: String,
    pub framework: Option<String>,
}

/// Receives the full run list after a change.
pub type Changed = Arc<dyn Fn(Vec<RunSnapshot>) + Send + Sync>;

struct Run {
    snapshot: RunSnapshot,
    pid: Option<u32>,
    framework: Option<String>,
    stop_in_flight: bool,
}

#[derive(Default)]
struct State {
    runs: Vec<Run>,
    closed: bool,
    publish_pending: bool,
}

struct Shared {
    state: Mutex<State>,
    changed: Changed,
}

/// The registry of run processes. Cloning is not offered; share it behind an `Arc` when threads need it.
pub struct RunProcesses {
    shared: Arc<Shared>,
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Keeps only the last `MAX_OUTPUT_CHARS` characters of a log.
fn append_bounded(output: &mut String, text: &str) {
    output.push_str(text);
    let extra = output.chars().count().saturating_sub(MAX_OUTPUT_CHARS);
    if extra > 0 {
        let cut = output
            .char_indices()
            .nth(extra)
            .map(|(index, _)| index)
            .unwrap_or(output.len());
        output.drain(..cut);
    }
}

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn find_mut<'a>(state: &'a mut State, id: &str) -> Option<&'a mut Run> {
    state.runs.iter_mut().find(|run| run.snapshot.id == id)
}

impl RunProcesses {
    /// Creates an empty registry that reports every change to `changed`.
    pub fn new(changed: Changed) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                changed,
            }),
        }
    }

    /// Every run, oldest first.
    pub fn list(&self) -> Vec<RunSnapshot> {
        lock(&self.shared)
            .runs
            .iter()
            .map(|run| run.snapshot.clone())
            .collect()
    }

    /// Live runs with their process ids, for the port scanner.
    pub fn port_roots(&self) -> Vec<PortRoot> {
        lock(&self.shared)
            .runs
            .iter()
            .filter_map(|run| {
                let pid = run.pid.filter(|_| run.snapshot.status.is_active())?;
                let snapshot = &run.snapshot;
                Some(PortRoot {
                    pid,
                    id: snapshot.id.clone(),
                    project_id: snapshot.project_id.clone(),
                    name: snapshot.name.clone(),
                    output: snapshot.output.clone(),
                    framework: run.framework.clone(),
                })
            })
            .collect()
    }

    /// Starts a command in `cwd`. A spawn failure still returns a snapshot, marked failed with the reason in its output.
    pub fn start(
        &self,
        target: &RunTarget,
        command: &RunCommand,
        cwd: &std::path::Path,
    ) -> ServiceResult<RunSnapshot> {
        self.check_can_start(target, command)?;
        let spec = prepare_run_command(command)?;
        let spawned = launch_command(&spec, cwd).spawn();
        let (pid, failure) = match &spawned {
            Ok(child) => (Some(child.id()), None),
            Err(error) => (None, Some(format!("\nRun failed: {error}\n"))),
        };
        let snapshot = RunSnapshot {
            id: new_run_id(),
            command_id: command.id.clone(),
            name: command.name.clone(),
            project_id: target.project_id.clone(),
            folder: target.folder.clone(),
            cwd: cwd.to_string_lossy().into_owned(),
            display: command.display.clone(),
            status: if failure.is_some() {
                RunStatus::Failed
            } else {
                RunStatus::Running
            },
            output: failure.unwrap_or_default(),
            exit_code: None,
            started_at: now_millis(),
        };
        {
            let mut state = lock(&self.shared);
            state.runs.push(Run {
                snapshot: snapshot.clone(),
                pid,
                framework: command.framework.clone(),
                stop_in_flight: false,
            });
            prune(&mut state.runs);
        }
        if let Ok(child) = spawned {
            self.watch(snapshot.id.clone(), child);
        }
        self.publish_now();
        Ok(snapshot)
    }

    fn check_can_start(&self, target: &RunTarget, command: &RunCommand) -> ServiceResult<()> {
        let state = lock(&self.shared);
        if state.closed {
            return Err(ServiceError::new("Run manager is closed."));
        }
        let active: Vec<&Run> = state
            .runs
            .iter()
            .filter(|run| run.snapshot.status.is_active())
            .collect();
        if active.iter().any(|run| {
            run.snapshot.folder == target.folder && run.snapshot.command_id == command.id
        }) {
            return Err(ServiceError::new(
                "This command is already running in this checkout. Stop it before running again.",
            ));
        }
        if active.len() >= MAX_ACTIVE {
            return Err(ServiceError::new(
                "Eight commands are already running. Stop a command first.",
            ));
        }
        Ok(())
    }

    /// Stops a run's process tree. A second Stop while one is in flight returns at once.
    pub fn stop(&self, id: &str) -> ServiceResult<()> {
        let pid = {
            let mut state = lock(&self.shared);
            let Some(run) = find_mut(&mut state, id) else {
                return Ok(());
            };
            if !run.snapshot.status.is_active() || run.stop_in_flight {
                return Ok(());
            }
            let Some(pid) = run.pid else {
                return Err(ServiceError::new("Run has no process to stop."));
            };
            run.snapshot.status = RunStatus::Stopping;
            run.stop_in_flight = true;
            pid
        };
        self.publish_now();
        let outcome = kill_run_tree(pid);
        let failed = outcome.is_err();
        {
            let mut state = lock(&self.shared);
            if let Some(run) = find_mut(&mut state, id) {
                run.stop_in_flight = false;
                if failed {
                    if run.snapshot.status == RunStatus::Stopping {
                        run.snapshot.status = RunStatus::Running;
                    }
                    append_bounded(&mut run.snapshot.output, STOP_FAILED_NOTE);
                }
            }
        }
        if failed {
            self.publish_now();
        }
        outcome
    }

    /// Closes the registry and stops every run that is still active.
    pub fn dispose(&self) {
        let ids: Vec<String> = {
            let mut state = lock(&self.shared);
            state.closed = true;
            state
                .runs
                .iter()
                .filter(|run| run.snapshot.status.is_active() && run.pid.is_some())
                .map(|run| run.snapshot.id.clone())
                .collect()
        };
        for id in ids {
            let _ = self.stop(&id);
        }
    }

    fn watch(&self, id: String, mut child: Child) {
        let shared = Arc::clone(&self.shared);
        thread::spawn(move || {
            let readers = [
                child
                    .stdout
                    .take()
                    .map(|pipe| pump(Arc::clone(&shared), id.clone(), pipe)),
                child
                    .stderr
                    .take()
                    .map(|pipe| pump(Arc::clone(&shared), id.clone(), pipe)),
            ];
            for reader in readers.into_iter().flatten() {
                let _ = reader.join();
            }
            let code = child.wait().ok().and_then(|status| status.code());
            finish(&shared, &id, code);
        });
    }

    fn publish_now(&self) {
        let list = {
            let state = lock(&self.shared);
            if state.closed {
                return;
            }
            state
                .runs
                .iter()
                .map(|run| run.snapshot.clone())
                .collect::<Vec<_>>()
        };
        (self.shared.changed)(list);
    }
}

/// Output readers call this; publishing is coalesced so a chatty process does not flood the interface.
fn publish_soon(shared: &Arc<Shared>) {
    {
        let mut state = lock(shared);
        if state.publish_pending || state.closed {
            return;
        }
        state.publish_pending = true;
    }
    let shared = Arc::clone(shared);
    thread::spawn(move || {
        thread::sleep(PUBLISH_DELAY);
        let list = {
            let mut state = lock(&shared);
            state.publish_pending = false;
            if state.closed {
                return;
            }
            state
                .runs
                .iter()
                .map(|run| run.snapshot.clone())
                .collect::<Vec<_>>()
        };
        (shared.changed)(list);
    });
}

fn pump<R: Read + Send + 'static>(
    shared: Arc<Shared>,
    id: String,
    mut pipe: R,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut decoder = Utf8Stream::new();
        let mut buffer = [0u8; 8192];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    let text = decoder.push(&buffer[..read]);
                    append_output(&shared, &id, &text);
                }
            }
        }
        let tail = decoder.finish();
        append_output(&shared, &id, &tail);
    })
}

fn append_output(shared: &Arc<Shared>, id: &str, text: &str) {
    if text.is_empty() {
        return;
    }
    {
        let mut state = lock(shared);
        if let Some(run) = find_mut(&mut state, id) {
            append_bounded(&mut run.snapshot.output, text);
        }
    }
    publish_soon(shared);
}

fn finish(shared: &Arc<Shared>, id: &str, code: Option<i32>) {
    {
        let mut state = lock(shared);
        if let Some(run) = find_mut(&mut state, id) {
            run.snapshot.status = match run.snapshot.status {
                RunStatus::Stopping => RunStatus::Stopped,
                RunStatus::Failed => RunStatus::Failed,
                _ if code == Some(0) => RunStatus::Exited,
                _ => RunStatus::Failed,
            };
            run.snapshot.exit_code = code;
            run.pid = None;
        }
    }
    let list = {
        let state = lock(shared);
        if state.closed {
            return;
        }
        state
            .runs
            .iter()
            .map(|run| run.snapshot.clone())
            .collect::<Vec<_>>()
    };
    (shared.changed)(list);
}

/// Drops the oldest finished runs once more than `MAX_RETAINED` are held. Active runs are never dropped.
fn prune(runs: &mut Vec<Run>) {
    let mut index = 0;
    while runs.len() > MAX_RETAINED && index < runs.len() {
        if runs[index].snapshot.status.is_active() {
            index += 1;
        } else {
            runs.remove(index);
        }
    }
}

pub(crate) fn new_run_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = next_sequence();
    format!("run-{nanos:x}-{seq:x}")
}

fn next_sequence() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(1);
    SEQUENCE.fetch_add(1, Ordering::Relaxed)
}
