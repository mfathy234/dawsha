//! The Services layout's work: finding the run commands of a folder, starting and stopping them, reading the dev ports, sampling
//! the processes and checking or updating packages. Every call blocks, so the window runs each one on a background task.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dawsha_services::deps_outdated::{DepsCommand, DepsProject, UpdateTarget};
use dawsha_services::deps_scan::detect_projects_in;
use dawsha_services::deps_service::{CheckedPackages, DepsRunner, DepsService, RunOutcome};
use dawsha_services::dev_port_scan::{system_deps, DevPorts, PortsSnapshot, StopTarget, TaskKill};
use dawsha_services::known_folder::{known_project_folder, ProjectFolder};
use dawsha_services::live_sampler::{system_live_sampler, LiveSnapshot, SystemLiveSampler};
use dawsha_services::run_commands::{RunCommand, RunTarget};
use dawsha_services::run_discovery::{discover_run_commands, DiscoveryOptions};
use dawsha_services::run_launch::resolve_executable;
use dawsha_services::run_paths::run_path;
use dawsha_services::run_processes::{PortRoot, RunProcesses, RunSnapshot};
use dawsha_services::{ServiceError, ServiceResult};

/// How long a restart waits for the old run to stop before it starts the command again.
const STOP_WAIT: Duration = Duration::from_secs(5);
/// How often a restart checks whether the old run has stopped.
const STOP_POLL: Duration = Duration::from_millis(100);
/// The longest a package-manager command may run before it is ended.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(900);
/// The most output kept from one package-manager command.
const MAX_OUTPUT: u64 = 2 * 1024 * 1024;
/// Windows flag that keeps a console window from opening for the child process.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The sentence shown when a command is started while the same command is still running.
pub const ALREADY_RUNNING: &str = "This command is already running. Stop it before running again.";
/// The sentence shown when the folder is not a folder Dawsha can run commands in.
const NOT_A_CHECKOUT: &str = "This folder cannot be used for run commands.";

/// The commands found in a folder, and the package projects in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovered {
    pub folder: String,
    pub commands: Vec<RunCommand>,
    pub warnings: Vec<String>,
    pub projects: Vec<DepsProject>,
}

/// The services the Services layout uses, shared by every background task.
pub struct Runtime {
    runs: Arc<RunProcesses>,
    ports: DevPorts,
    sampler: SystemLiveSampler,
    deps: DepsService,
}

impl Runtime {
    /// Creates the registry, the port scanner, the sampler and the dependency service. Nothing is read until a call asks.
    pub fn new() -> Self {
        let runs = Arc::new(RunProcesses::new(Arc::new(|_| {})));
        let for_ports = Arc::clone(&runs);
        let context = Box::new(move || (Vec::new(), for_ports.port_roots()));
        let self_pid = std::process::id();
        Self {
            ports: DevPorts::new(system_deps(self_pid, None, context)),
            runs,
            sampler: system_live_sampler(),
            deps: DepsService::new(now_millis),
        }
    }

    /// Finds the run commands and package projects of a folder. The folder must exist; it is canonicalised first.
    pub fn discover(&self, folder: &str) -> ServiceResult<Discovered> {
        let target = target_for(folder)?;
        let detected =
            discover_run_commands(Path::new(&target.folder), &DiscoveryOptions::default())?;
        let projects = detect_projects_in(Path::new(&target.folder));
        Ok(Discovered {
            folder: target.folder,
            commands: detected.commands,
            warnings: detected.warnings,
            projects,
        })
    }

    /// The runs of this registry, oldest first.
    pub fn runs(&self) -> Vec<RunSnapshot> {
        self.runs.list()
    }

    /// Starts a command in a folder. Refuses when the same command is already running there.
    pub fn start(&self, folder: &str, command: &RunCommand) -> ServiceResult<RunSnapshot> {
        let target = target_for(folder)?;
        let active = self.runs.list().iter().any(|run| {
            run.folder == target.folder && run.command_id == command.id && run.status.is_active()
        });
        if active {
            return Err(ServiceError::new(ALREADY_RUNNING));
        }
        let root = PathBuf::from(&target.folder);
        let cwd = run_path(&root, &command.cwd, true)?;
        run_path(&root, &command.source, false)?;
        self.runs.start(&target, command, &cwd)
    }

    /// Stops one run by id.
    pub fn stop(&self, run_id: &str) -> ServiceResult<()> {
        self.runs.stop(run_id)
    }

    /// Stops a running command, waits for it to end, then starts it again.
    pub fn restart(&self, folder: &str, command: &RunCommand) -> ServiceResult<RunSnapshot> {
        let target = target_for(folder)?;
        let active = self.runs.list().into_iter().find(|run| {
            run.folder == target.folder && run.command_id == command.id && run.status.is_active()
        });
        if let Some(run) = active {
            self.runs.stop(&run.id)?;
            wait_until_stopped(&self.runs, &run.id);
        }
        self.start(folder, command)
    }

    /// The listening dev ports; a reading younger than two seconds is reused unless `force` is set.
    pub fn ports(&self, force: bool) -> Result<PortsSnapshot, String> {
        self.ports.read(force)
    }

    /// Stops the process behind a port, as the scanner confirms it is still the process the user saw.
    pub fn free_port(&self, target: StopTarget) -> Result<(), String> {
        self.ports.stop(target, &TaskKill)
    }

    /// The CPU and memory of the given processes now.
    pub fn sample(&self, pids: &[u32]) -> LiveSnapshot {
        self.sampler.touch(pids, &[])
    }

    /// The process ids of the live runs, by run id.
    pub fn run_pids(&self) -> Vec<PortRoot> {
        self.runs.port_roots()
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
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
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
fn wait_until_stopped(runs: &RunProcesses, id: &str) {
    let deadline = Instant::now() + STOP_WAIT;
    while Instant::now() < deadline {
        let active = runs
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

/// Runs a package manager's command as a hidden child process. Its output is returned once it ends; a command that runs past the limit is ended.
pub struct SystemDepsRunner;

impl DepsRunner for SystemDepsRunner {
    fn run(&self, command: &DepsCommand, cwd: &Path, on_data: &mut dyn FnMut(&str)) -> RunOutcome {
        match run_hidden(command, cwd) {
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

fn run_hidden(command: &DepsCommand, cwd: &Path) -> Result<RunOutcome, String> {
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
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            return Err("The command ran too long and was stopped.".to_string());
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
