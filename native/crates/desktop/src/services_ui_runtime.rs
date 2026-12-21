//! The Services layout's work: finding the run commands of a folder, starting and stopping them, saving local commands, reading the
//! dev ports, sampling the processes and containers and checking or updating packages. Every call blocks, so the window runs each
//! one on a background task.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dawsha_services::deps_outdated::{DepsCommand, DepsProject, UpdateTarget};
use dawsha_services::deps_scan::detect_projects_in;
use dawsha_services::deps_service::{CheckedPackages, DepsRunner, DepsService, RunOutcome};
use dawsha_services::dev_port_scan::{system_deps, DevPorts, PortsSnapshot, StopTarget, TaskKill};
use dawsha_services::dev_ports::PtyRoot;
use dawsha_services::known_folder::{known_project_folder, ProjectFolder};
use dawsha_services::live_sampler::{system_live_sampler, LiveSnapshot, SystemLiveSampler};
use dawsha_services::local_command::SystemCommands;
use dawsha_services::run_commands::{RunCommand, RunCustomCommand, RunOverride, RunTarget};
use dawsha_services::run_launch::resolve_executable;
use dawsha_services::run_processes::{PortRoot, RunProcesses, RunSnapshot};
use dawsha_services::run_service::{RunCommandService, RunDiscovery};
use dawsha_services::service_resources::{
    environment_files, follow_container_log, list_containers, Container, ContainerLogBuffer,
    EnvironmentFile,
};
use dawsha_services::{ServiceError, ServiceResult};
use serde_json::{json, Value};

use crate::services_run_store::SettingsRunStore;

/// How long a restart waits for the old run to stop before it starts the command again.
const STOP_WAIT: Duration = Duration::from_secs(5);
/// How often a restart checks whether the old run has stopped.
const STOP_POLL: Duration = Duration::from_millis(100);
/// The most output kept from one package-manager command.
const MAX_OUTPUT: u64 = 2 * 1024 * 1024;
/// Windows flag that keeps a console window from opening for the child process.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The sentence shown when a command is started while the same command is still running.
pub const ALREADY_RUNNING: &str = "This command is already running. Stop it before running again.";
/// The sentence shown when the folder is not a folder Dawsha can run commands in.
const NOT_A_CHECKOUT: &str = "This folder cannot be used for run commands.";

/// The commands found in a folder, the package projects in it, the local commands saved for it and its environment files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovered {
    pub folder: String,
    /// The id of the detection pass, which a start names.
    pub selection_id: String,
    pub commands: Vec<RunCommand>,
    pub warnings: Vec<String>,
    pub local: Vec<RunCustomCommand>,
    pub projects: Vec<DepsProject>,
    pub environments: Vec<EnvironmentFile>,
    pub env_error: Option<String>,
}

/// The services the Services layout uses, shared by every background task.
pub struct Runtime {
    commands: Arc<RunCommandService<SettingsRunStore>>,
    store: SettingsRunStore,
    panes: Arc<Mutex<Vec<PtyRoot>>>,
    ports: DevPorts,
    sampler: SystemLiveSampler,
    deps: DepsService,
    log_stop: Mutex<Option<Arc<AtomicBool>>>,
    log_buffer: Mutex<Arc<Mutex<Result<ContainerLogBuffer, String>>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Runtime {
    /// Creates the run service, the port scanner, the sampler and the dependency service. Nothing is read until a call asks.
    pub fn new() -> Self {
        let store = SettingsRunStore::default();
        let runs = RunProcesses::new(Arc::new(|_| {}));
        let commands = Arc::new(RunCommandService::new(store.clone(), runs));
        let panes: Arc<Mutex<Vec<PtyRoot>>> = Arc::new(Mutex::new(Vec::new()));
        let for_ports = Arc::clone(&commands);
        let for_panes = Arc::clone(&panes);
        let context = Box::new(move || (lock(&for_panes).clone(), for_ports.port_roots()));
        let self_pid = std::process::id();
        Self {
            ports: DevPorts::new(system_deps(self_pid, None, context)),
            commands,
            store,
            panes,
            sampler: system_live_sampler(),
            deps: DepsService::new(now_millis),
            log_stop: Mutex::new(None),
            log_buffer: Mutex::new(Arc::new(Mutex::new(Ok(ContainerLogBuffer::default())))),
        }
    }

    /// Replaces the local commands the run service knows, as the settings file has them.
    pub fn load_overrides(&self, overrides: Vec<RunOverride>) {
        self.store.set_overrides(overrides);
    }

    /// The local commands saved for every checkout, for the settings file.
    pub fn overrides(&self) -> Vec<RunOverride> {
        self.store.overrides()
    }

    /// Tells the port scanner which terminal panes own which shell processes.
    pub fn set_panes(&self, roots: Vec<PtyRoot>) {
        *lock(&self.panes) = roots;
    }

    /// Finds the run commands, package projects and environment files of a folder. The folder must exist; it is canonicalised first.
    pub fn discover(&self, folder: &str) -> ServiceResult<Discovered> {
        let target = target_for(folder)?;
        self.store.allow_folder(&target.folder);
        let found: RunDiscovery =
            self.commands
                .discover(&target.folder, &target.folder, None, None)?;
        let root = Path::new(&target.folder);
        let (environments, env_error) = environment_files(Some(root));
        Ok(Discovered {
            folder: target.folder.clone(),
            selection_id: found.selection_id,
            commands: found.commands,
            warnings: found.warnings,
            local: found.overrides,
            projects: detect_projects_in(root),
            environments,
            env_error,
        })
    }

    /// The local Docker containers. Docker's own failure is given as the sentence the panel shows.
    pub fn containers(&self) -> Result<Vec<Container>, String> {
        match list_containers(&SystemCommands) {
            (containers, None) => Ok(containers),
            (_, Some(error)) => Err(error),
        }
    }

    /// Starts following one container's log, replacing any previous follower.
    pub fn start_container_log(&self, id: &str) {
        self.stop_container_log();
        let buffer = Arc::new(Mutex::new(Ok(ContainerLogBuffer::default())));
        *lock(&self.log_buffer) = Arc::clone(&buffer);
        let stop = Arc::new(AtomicBool::new(false));
        *lock(&self.log_stop) = Some(Arc::clone(&stop));
        let id = id.to_string();
        thread::spawn(move || {
            let result = follow_container_log(&SystemCommands, &id, &stop, &mut |line| {
                if let Ok(log) = &mut *lock(&buffer) {
                    log.append(line);
                }
            });
            if let Err(error) = result {
                *lock(&buffer) = Err(error.message().to_string());
            }
        });
    }

    /// Stops the active container log process, if there is one.
    pub fn stop_container_log(&self) {
        if let Some(stop) = lock(&self.log_stop).take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// The current live container log text.
    pub fn container_log_snapshot(&self) -> Result<String, String> {
        let buffer = Arc::clone(&lock(&self.log_buffer));
        let snapshot = match &*lock(&buffer) {
            Ok(log) => Ok(log.text()),
            Err(error) => Err(error.clone()),
        };
        snapshot
    }

    /// The runs of this registry, oldest first.
    pub fn runs(&self) -> Vec<RunSnapshot> {
        self.commands.list()
    }

    /// Starts a command the last detection pass in a folder offered. Refuses when the same command is already running there.
    pub fn start(
        &self,
        folder: &str,
        selection_id: &str,
        command: &RunCommand,
    ) -> ServiceResult<RunSnapshot> {
        let target = target_for(folder)?;
        if self.active_run(&target.folder, &command.id).is_some() {
            return Err(ServiceError::new(ALREADY_RUNNING));
        }
        self.commands.start(selection_id, &command.id)
    }

    /// Stops one run by id.
    pub fn stop(&self, run_id: &str) -> ServiceResult<()> {
        self.commands.stop(run_id)
    }

    /// Stops a running command, waits for it to end, then starts it again.
    pub fn restart(
        &self,
        folder: &str,
        selection_id: &str,
        command: &RunCommand,
    ) -> ServiceResult<RunSnapshot> {
        let target = target_for(folder)?;
        if let Some(run) = self.active_run(&target.folder, &command.id) {
            self.commands.stop(&run.id)?;
            wait_until_stopped(&self.commands, &run.id);
        }
        self.start(folder, selection_id, command)
    }

    /// Saves the local commands of a folder, replacing the ones it had. The window persists them with the settings.
    pub fn save_local(&self, folder: &str, commands: &[RunCustomCommand]) -> ServiceResult<()> {
        let target = target_for(folder)?;
        self.store.allow_folder(&target.folder);
        let raw = Value::Array(commands.iter().map(local_json).collect());
        self.commands.save(&target.folder, &target.folder, &raw)
    }

    /// The listening dev ports; a reading younger than two seconds is reused unless `force` is set.
    pub fn ports(&self, force: bool) -> Result<PortsSnapshot, String> {
        self.ports.read(force)
    }

    /// Stops the process behind a port, as the scanner confirms it is still the process the user saw.
    pub fn free_port(&self, target: StopTarget) -> Result<(), String> {
        self.ports.stop(target, &TaskKill)
    }

    /// The CPU and memory of the given processes and containers now.
    pub fn sample(&self, pids: &[u32], containers: &[String]) -> LiveSnapshot {
        self.sampler.touch(pids, containers)
    }

    /// The live runs with their process ids, for matching a run to its process.
    pub fn run_pids(&self) -> Vec<PortRoot> {
        self.commands.port_roots()
    }

    /// Checks a project's packages with its manager's outdated command.
    pub fn check(&self, folder: &str, project_id: &str) -> Result<CheckedPackages, String> {
        let root = target_for(folder).map_err(|error| error.message().to_string())?;
        self.deps
            .check(Path::new(&root.folder), project_id, &SystemDepsRunner)
    }

    /// Runs the update commands for the given packages of a project, one after another.
    pub fn update(
        &self,
        folder: &str,
        project_id: &str,
        targets: &[UpdateTarget],
    ) -> Result<Vec<String>, String> {
        let root = target_for(folder).map_err(|error| error.message().to_string())?;
        self.deps.update(
            Path::new(&root.folder),
            project_id,
            targets,
            &SystemDepsRunner,
            &mut |_| {},
        )
    }

    fn active_run(&self, folder: &str, command_id: &str) -> Option<RunSnapshot> {
        self.commands.list().into_iter().find(|run| {
            run.folder == folder && run.command_id == command_id && run.status.is_active()
        })
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}

/// The JSON shape the run service reads a local command from.
fn local_json(command: &RunCustomCommand) -> Value {
    json!({
        "id": command.id,
        "name": command.name,
        "cwd": command.cwd,
        "shellCommand": command.shell_command
    })
}

/// The canonical run target of a folder. Any folder that exists is its own project here.
fn target_for(folder: &str) -> ServiceResult<RunTarget> {
    let project = ProjectFolder {
        id: folder.to_string(),
        folder: folder.to_string(),
    };
    let canonical = known_project_folder(&[project], folder)
        .ok_or_else(|| ServiceError::new(NOT_A_CHECKOUT))?;
    Ok(RunTarget {
        project_id: folder.to_string(),
        folder: canonical.to_string_lossy().into_owned(),
    })
}

/// Polls the registry until the run is no longer active, or the wait runs out.
fn wait_until_stopped(commands: &RunCommandService<SettingsRunStore>, id: &str) {
    let deadline = Instant::now() + STOP_WAIT;
    while Instant::now() < deadline {
        let active = commands
            .list()
            .iter()
            .any(|run| run.id == id && run.status.is_active());
        if !active {
            return;
        }
        thread::sleep(STOP_POLL);
    }
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Runs a package manager's command as a hidden child process. Its output is returned once it ends; a command that runs past its timeout is ended.
pub struct SystemDepsRunner;

impl DepsRunner for SystemDepsRunner {
    fn run(
        &self,
        command: &DepsCommand,
        cwd: &Path,
        timeout: Duration,
        on_data: &mut dyn FnMut(&str),
    ) -> RunOutcome {
        match run_hidden(command, cwd, timeout) {
            Ok(outcome) => {
                on_data(&outcome.stdout);
                outcome
            }
            Err(error) => RunOutcome {
                error: Some(error),
                ..RunOutcome::default()
            },
        }
    }
}

fn run_hidden(command: &DepsCommand, cwd: &Path, timeout: Duration) -> Result<RunOutcome, String> {
    let executable = resolve_executable(command.program)
        .ok_or_else(|| format!("{} is not installed or not on PATH.", command.program))?;
    let mut process = Command::new(executable);
    process
        .args(&command.args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("npm_config_update_notifier", "false")
        .env("npm_config_fund", "false")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = process
        .spawn()
        .map_err(|error| format!("Could not start {}: {error}", command.program))?;
    let stdout = child.stdout.take().map(read_limited);
    let stderr = child.stderr.take().map(read_limited);
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            return Err("The command took too long and was stopped.".to_string());
        }
        thread::sleep(STOP_POLL);
    };
    Ok(RunOutcome {
        code: status.code(),
        stdout: collect(stdout),
        stderr: collect(stderr),
        error: None,
    })
}

fn read_limited<R: Read + Send + 'static>(mut pipe: R) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut out = Vec::new();
        let _ = pipe.by_ref().take(MAX_OUTPUT).read_to_end(&mut out);
        out
    })
}

fn collect(handle: Option<thread::JoinHandle<Vec<u8>>>) -> String {
    handle
        .and_then(|h| h.join().ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}
