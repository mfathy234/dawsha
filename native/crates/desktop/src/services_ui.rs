//! The Services layout's state and rules: the folder it shows, its run commands and runs, the dev ports, the resource history,
//! the packages and the confirmations waiting for the person. The rules are pure so they can be tested; the work is in
//! `services_ui_runtime` and the window's handlers are in `app::services_ui`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::live_requests::Snapshot as LiveRequestSnapshot;
use dawsha_services::deps_outdated::{
    display_command, update_commands, BumpKind, DepsProject, OutdatedPackage, UpdateTarget,
};
use dawsha_services::deps_service::CheckedPackages;
use dawsha_services::dev_port_actions::{can_offer_stop, stop_confirmation};
use dawsha_services::dev_port_scan::{PortsSnapshot, StopTarget};
use dawsha_services::dev_ports::DevPort;
use dawsha_services::live_sampler::LiveSnapshot;
use dawsha_services::process_activity::ProcessActivity;
use dawsha_services::run_commands::RunCommand;
use dawsha_services::run_processes::{RunSnapshot, RunStatus};
use dawsha_services::service_history::{
    graph_ceiling, spark_points, HistoryRange, PerformanceControls, Reading, ResourceSample,
    ServiceHistory,
};
use dawsha_services::service_log_files::{LogChunk, SelectedLog};
use dawsha_services::service_logs::{service_lines, LogRow, ServiceOutput};
use dawsha_services::service_resources::Container;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::services_ui_runtime::{Discovered, Runtime};

/// The pages the Services layout shows, in the order of its tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Overview,
    Logs,
    Containers,
    Environments,
    Ports,
    Performance,
    Databases,
}

/// The pages with their tab labels, as Electron names them.
pub const PAGES: [(Page, &str); 7] = [
    (Page::Overview, "Overview"),
    (Page::Logs, "Logs"),
    (Page::Containers, "Containers"),
    (Page::Environments, "Environments"),
    (Page::Ports, "Ports"),
    (Page::Performance, "Performance"),
    (Page::Databases, "Databases"),
];

/// How often the Docker containers are read again while a page that shows them is on screen.
pub const CONTAINERS_EVERY: Duration = Duration::from_secs(5);

/// The local command the person is writing, before it is saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalDraft {
    pub name: String,
    pub cwd: String,
    pub shell: String,
}

/// How often the processes of the selected service are sampled while the layout is on screen.
pub const SAMPLE_EVERY: Duration = Duration::from_secs(1);
/// How often the dev ports are read again while the layout is on screen; the scanner reuses a reading younger than two seconds.
pub const PORTS_EVERY: Duration = Duration::from_secs(2);
/// The most log lines shown at once.
pub const LOG_ROWS: usize = 300;
/// The seconds of history the graph shows.
pub const GRAPH_SECONDS: i64 = 300;
/// The step the CPU graph rounds its ceiling to, in percent.
pub const CPU_STEP: f64 = 10.0;
/// The step the memory graph rounds its ceiling to, in megabytes.
pub const MEMORY_STEP_MB: f64 = 64.0;

/// A confirmation waiting for the person: what it will do, and the words shown on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Ends the process behind a dev port.
    StopPort {
        target: StopTarget,
        name: String,
        port: u16,
        title: String,
        body: String,
        confirm: String,
    },
    /// Removes one local command of the folder.
    RemoveLocal {
        id: String,
        title: String,
        body: String,
        confirm: String,
    },
    /// Updates packages of one project with its package manager.
    UpdatePackages {
        project_id: String,
        manager: &'static str,
        packages: Vec<UpdateTarget>,
        title: String,
        body: String,
        confirm: String,
    },
}

/// The graph's lines and their ceilings, in the box the canvas draws into.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphLines {
    pub cpu: Vec<(f64, f64)>,
    pub memory: Vec<(f64, f64)>,
    pub cpu_ceiling: f64,
    pub memory_ceiling: f64,
}

/// Everything the Services layout keeps between frames.
pub struct ServicesState {
    /// The services, shared with the background tasks.
    pub runtime: Arc<Runtime>,
    /// The folder the layout shows; a different folder starts again from nothing.
    pub folder: Option<String>,
    /// The run commands and package projects found in the folder.
    pub discovered: Option<Discovered>,
    /// Whether the commands are being looked for.
    pub discovering: bool,
    /// Current asynchronous run configuration chooser id.
    pub config_request: u64,
    /// Why the folder could not be read.
    pub error: Option<String>,
    /// The command the person selected, by id.
    pub selected: Option<String>,
    /// Every run, oldest first, as it was last read.
    pub runs: Vec<RunSnapshot>,
    /// The selected external service log and latest appended lines.
    pub service_log: Option<ServiceLogView>,
    /// Earliest time to follow the selected service log again.
    pub service_log_next: Option<Instant>,
    /// Whether one follow read is running.
    pub service_log_busy: bool,
    /// Current pick dialog, and the process and port it belongs to.
    pub service_log_request: Option<(u64, u32, u16)>,
    /// Next service log pick request id.
    pub next_service_log_request: u64,
    /// The dev ports as they were last read.
    pub ports: Option<PortsSnapshot>,
    /// Why the ports could not be read.
    pub ports_error: Option<String>,
    /// The earliest moment the ports are read again.
    pub ports_next: Option<Instant>,
    /// Whether a port read is running.
    pub ports_busy: bool,
    /// The earliest moment the selected service is sampled again.
    pub sample_next: Option<Instant>,
    /// Whether a sample is running.
    pub sample_busy: bool,
    /// The CPU and memory of each sampled run, for the graph.
    pub history: ServiceHistory,
    /// The packages found by the last check.
    pub deps: Option<CheckedPackages>,
    /// Why the last check or update failed.
    pub deps_error: Option<String>,
    /// Whether a check is running.
    pub deps_busy: bool,
    /// Whether a start, stop, restart, port free or update is running.
    pub busy: bool,
    /// The log search text.
    pub log_query: String,
    /// The log level filter: "", "info", "warn" or "error".
    pub log_level: String,
    /// The confirmation waiting for the person.
    pub ask: Option<Ask>,
    /// The result of the last action: its text, and whether it failed.
    pub notice: Option<(String, bool)>,
    /// The page the layout shows.
    pub page: Page,
    /// Whether the overflow page menu is open.
    pub more_open: bool,
    /// The Docker containers as they were last read.
    pub containers: Vec<Container>,
    /// Why Docker could not list the containers.
    pub docker_error: Option<String>,
    /// The earliest moment the containers are read again.
    pub containers_next: Option<Instant>,
    /// Whether a container read is running.
    pub containers_busy: bool,
    /// The container whose log is shown, by id.
    pub container_id: Option<String>,
    /// The log of the shown container, or why it could not be read.
    pub container_log: Option<Result<String, String>>,
    /// The page of environment keys shown.
    pub env_page: usize,
    /// The packages picked for the next update, by name.
    pub picked: Vec<String>,
    /// The local command being written.
    pub draft: LocalDraft,
    /// The Performance item selected, by key.
    pub perf_selected: Option<String>,
    /// Process activity for the selected performance item, or the last read error.
    pub process_activity: Option<(String, Result<Vec<ProcessActivity>, String>)>,
    /// The latest HTTP request rows for the selected Performance item.
    pub live_requests: Option<(String, LiveRequestSnapshot)>,
    /// Whether the current HTTP request read is running.
    pub live_requests_busy: bool,
    /// When the next HTTP request read may start.
    pub live_requests_next: Option<Instant>,
    /// Distinguishes the current request feed from late results of an older selection.
    pub live_requests_ticket: u64,
    /// The Performance page's history range and sampling state.
    pub performance: PerformanceControls,
    /// What the screen keeps for the person.
    pub view: crate::services_view::ViewState,
}

/// A service log selected in the Services window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceLogView {
    /// Window process id that owns the attachment.
    pub owner: u32,
    /// Dev port process that the log describes.
    pub pid: u32,
    /// Port the user selected.
    pub port: u16,
    /// Opaque selection id from the service log reader.
    pub id: String,
    /// File name shown in the log heading.
    pub name: String,
    /// Byte offset consumed so far.
    pub offset: Option<u64>,
    /// Latest bounded output.
    pub output: String,
    /// Last read error, if the file changed or became unavailable.
    pub error: Option<String>,
}

impl ServicesState {
    /// Creates the state with its services. Nothing is read until the layout opens.
    pub fn new() -> Self {
        Self::with_runtime(Arc::new(Runtime::new()), None)
    }

    /// Forgets what was read for a folder, keeping the services themselves.
    pub fn reset_for(&mut self, folder: Option<String>) {
        let runtime = Arc::clone(&self.runtime);
        if let Some(log) = &self.service_log {
            runtime.release_service_log(log.owner, &log.id);
        }
        // The page is the person's choice, not something read for the folder.
        let page = self.page;
        let view = std::mem::take(&mut self.view);
        // The listening ports belong to the computer, not to the folder.
        let ports = self.ports.take();
        let ports_error = self.ports_error.take();
        *self = Self::with_runtime(runtime, folder);
        self.page = page;
        self.ports = ports;
        self.ports_error = ports_error;
        self.view = crate::services_view::ViewState {
            chosen: view.chosen,
            runs_open: view.runs_open,
            all_ports: view.all_ports,
            usage: view.usage,
            followed: view.followed,
            run_filter: view.run_filter,
            ..Default::default()
        };
    }

    fn with_runtime(runtime: Arc<Runtime>, folder: Option<String>) -> Self {
        Self {
            runtime,
            folder,
            discovered: None,
            discovering: false,
            config_request: 0,
            error: None,
            selected: None,
            runs: Vec::new(),
            service_log: None,
            service_log_next: None,
            service_log_busy: false,
            service_log_request: None,
            next_service_log_request: 1,
            ports: None,
            ports_error: None,
            ports_next: None,
            ports_busy: false,
            sample_next: None,
            sample_busy: false,
            history: ServiceHistory::new(),
            deps: None,
            deps_error: None,
            deps_busy: false,
            busy: false,
            log_query: String::new(),
            log_level: String::new(),
            ask: None,
            notice: None,
            page: Page::Overview,
            more_open: false,
            containers: Vec::new(),
            docker_error: None,
            containers_next: None,
            containers_busy: false,
            container_id: None,
            container_log: None,
            env_page: 0,
            picked: Vec::new(),
            draft: LocalDraft::default(),
            perf_selected: None,
            process_activity: None,
            live_requests: None,
            live_requests_busy: false,
            live_requests_next: None,
            live_requests_ticket: 0,
            performance: PerformanceControls::default(),
            view: Default::default(),
        }
    }

    /// The command the person selected, when it is one of the discovered commands.
    pub fn selected_command(&self) -> Option<&RunCommand> {
        let id = self.selected.as_deref()?;
        self.discovered
            .as_ref()?
            .commands
            .iter()
            .find(|c| c.id == id)
    }

    /// The run of the selected command that is still active, if any.
    pub fn selected_run(&self) -> Option<&RunSnapshot> {
        let folder = self.discovered.as_ref()?.folder.as_str();
        let command = self.selected.as_deref()?;
        latest_active_run(&self.runs, folder, command)
    }
}

impl Default for ServicesState {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a read or a sample may start now: nothing is already running and the moment has come.
pub fn due(next: Option<Instant>, now: Instant, busy: bool) -> bool {
    !busy && next.is_none_or(|at| now >= at)
}

/// Runs sorted oldest first, ties broken by id, so the list keeps one order from read to read.
pub fn ordered_runs(runs: &[RunSnapshot]) -> Vec<RunSnapshot> {
    let mut sorted = runs.to_vec();
    sorted.sort_by(|a, b| {
        a.started_at
            .cmp(&b.started_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    sorted
}

/// The newest active run of a command in a folder.
pub fn latest_active_run<'a>(
    runs: &'a [RunSnapshot],
    folder: &str,
    command_id: &str,
) -> Option<&'a RunSnapshot> {
    runs.iter()
        .filter(|run| {
            run.folder == folder && run.command_id == command_id && run.status.is_active()
        })
        .max_by(|a, b| {
            a.started_at
                .cmp(&b.started_at)
                .then_with(|| a.id.cmp(&b.id))
        })
}

/// The newest run of a command in a folder, active or not.
pub fn latest_run<'a>(
    runs: &'a [RunSnapshot],
    folder: &str,
    command_id: &str,
) -> Option<&'a RunSnapshot> {
    runs.iter()
        .filter(|run| run.folder == folder && run.command_id == command_id)
        .max_by(|a, b| {
            a.started_at
                .cmp(&b.started_at)
                .then_with(|| a.id.cmp(&b.id))
        })
}

/// The label of how far a package moves: a major move may break the project.
pub fn bump_label(kind: BumpKind) -> &'static str {
    match kind {
        BumpKind::Major => "Major, may break",
        BumpKind::Minor => "Minor",
        BumpKind::Patch => "Patch",
        BumpKind::Other => "Other",
    }
}

/// The current time in epoch milliseconds, as the services' histories and uptimes use it.
pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// The word a run's status is shown as, lower case as the Electron window shows it.
pub fn status_word(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Running => "running",
        RunStatus::Stopping => "stopping",
        RunStatus::Stopped => "stopped",
        RunStatus::Exited => "exited",
        RunStatus::Failed => "failed",
    }
}

/// The confirmation for freeing a dev port, or None when Dawsha may not stop its process (a system service or itself).
pub fn port_stop_ask(port: &DevPort, owner: Option<&str>) -> Option<Ask> {
    if !can_offer_stop(port.noise, port.pid) {
        return None;
    }
    let text = stop_confirmation(port, owner);
    Some(Ask::StopPort {
        target: StopTarget {
            pid: port.pid,
            port: port.port,
            started_at: port.started_at,
        },
        name: port.name.clone(),
        port: port.port,
        title: text.title,
        body: text.body,
        confirm: text.confirm_label,
    })
}

/// The confirmation for updating packages, naming the package manager and the count. None when there is nothing to update.
pub fn update_ask(project: &DepsProject, packages: &[OutdatedPackage]) -> Option<Ask> {
    if packages.is_empty() {
        return None;
    }
    let targets: Vec<UpdateTarget> = packages
        .iter()
        .map(|p| UpdateTarget {
            name: p.name.clone(),
            version: p.latest.clone(),
        })
        .collect();
    let commands = update_commands(project.manager, &project.file, &targets).ok()?;
    let manager = dawsha_services::deps_outdated::manager_label(project.manager);
    let count = targets.len();
    let plural = if count == 1 { "package" } else { "packages" };
    let names: Vec<String> = targets.iter().map(|t| t.name.clone()).collect();
    let shown: Vec<String> = commands.iter().map(display_command).collect();
    Some(Ask::UpdatePackages {
        project_id: project.id.clone(),
        manager,
        packages: targets,
        title: format!("Update {count} {plural} with {manager}?"),
        body: format!(
            "This runs {} in {}, and changes its package files: {}.",
            shown.join(" then "),
            project.label,
            names.join(", ")
        ),
        confirm: format!("Update {count} {plural}"),
    })
}

/// The graph lines for a run's samples, scaled to a box of `width` by `height`.
pub fn graph_lines(samples: &[ResourceSample], width: f64, height: f64) -> GraphLines {
    let cpu: Vec<f64> = samples.iter().map(|s| s.cpu.unwrap_or(0.0)).collect();
    let memory: Vec<f64> = samples.iter().map(|s| s.memory_mb).collect();
    let cpu_peak = cpu.iter().copied().fold(0.0_f64, f64::max);
    let memory_peak = memory.iter().copied().fold(0.0_f64, f64::max);
    let cpu_ceiling = graph_ceiling(cpu_peak, CPU_STEP);
    let memory_ceiling = graph_ceiling(memory_peak, MEMORY_STEP_MB);
    let slots = samples.len().max(2);
    GraphLines {
        cpu: spark_points(&cpu, width, height, cpu_ceiling, slots),
        memory: spark_points(&memory, width, height, memory_ceiling, slots),
        cpu_ceiling,
        memory_ceiling,
    }
}

/// The log lines for the selected run, or for every run when none is selected, filtered by the search text and level.
pub fn log_rows(
    runs: &[RunSnapshot],
    selected: Option<&str>,
    query: &str,
    level: &str,
) -> Vec<LogRow> {
    let outputs: Vec<ServiceOutput> = runs
        .iter()
        .filter(|run| selected.is_none_or(|id| run.id == id))
        .map(|run| ServiceOutput {
            name: run.name.clone(),
            output: run.output.clone(),
        })
        .collect();
    service_lines(&outputs, query, level, LOG_ROWS)
}

/// The newest CPU and memory reading of the selected run, if it has been sampled.
pub fn latest_reading(history: &ServiceHistory, run_id: &str, now: i64) -> Option<ResourceSample> {
    history.window(run_id, GRAPH_SECONDS, now).last().copied()
}

/// The live snapshot's process readings, keyed by run id for the run's process id.
pub fn readings_for(live: &LiveSnapshot, run_id: &str, pid: u32) -> Vec<Reading> {
    live.processes
        .iter()
        .filter(|p| p.pid == pid)
        .map(|p| Reading {
            key: run_id.to_string(),
            memory_mb: p.memory_mb,
            cpu: p.cpu,
        })
        .collect()
}

/// The text of the sentence shown when there are no run commands in the folder.
pub const NO_COMMANDS: &str = "No run commands found in this folder.";

/// What the Services layout's tasks and buttons send to the window.
#[derive(Debug, Clone)]
pub enum Msg {
    /// The folder was read: its commands and packages, or why it could not be.
    Discovered(Result<Discovered, String>),
    /// The dev ports were read, or why they could not be.
    Ports(Result<PortsSnapshot, String>),
    /// The selected service was sampled at this time.
    Sampled { at: i64, readings: Vec<Reading> },
    /// A start, stop, restart, port free or update finished: its text, or why it failed.
    Done(Result<String, String>),
    /// The packages were checked, or the check failed.
    Checked(Result<CheckedPackages, String>),
    /// Show this command's run and log.
    Select(String),
    /// Start this command.
    Start(String),
    /// Choose a project run configuration file.
    ChooseConfig,
    /// The chosen run configuration was read, or the picker was cancelled.
    ConfigChosen {
        request_id: u64,
        folder: String,
        result: Result<Option<Discovered>, String>,
    },
    /// Restart this command.
    Restart(String),
    /// Stop this run.
    Stop(String),
    /// Opens a picker for this port's service log.
    ChooseServiceLog { pid: u32, port: u16 },
    /// The selected file was registered as a service log.
    ServiceLogSelected {
        request_id: u64,
        owner: u32,
        pid: u32,
        port: u16,
        result: Result<Option<SelectedLog>, String>,
    },
    /// Appended service log lines arrived.
    ServiceLogRead {
        id: String,
        result: Result<LogChunk, String>,
    },
    /// Releases the selected service log.
    ReleaseServiceLog,
    /// Ask to free this dev port.
    FreePort(DevPort),
    /// Check the project's packages.
    CheckPackages,
    /// Ask to update the outdated packages.
    AskUpdate,
    /// The person confirmed the waiting action.
    Confirm,
    /// The person cancelled the waiting action.
    Cancel,
    /// The log search text changed.
    LogQuery(String),
    /// The log level filter changed.
    LogLevel(String),
    /// Read the dev ports now.
    Refresh,
    /// Show this page.
    Page(Page),
    /// Toggle the overflow page menu.
    ToggleMore,
    /// The Docker containers were read, or why they could not be.
    Containers(Result<Vec<Container>, String>),
    /// Show the log of this container.
    ViewContainer(String),
    /// The log of a container was read, or why it could not be.
    ContainerLog {
        id: String,
        result: Result<String, String>,
    },
    /// Show this page of environment keys.
    EnvPage(usize),
    /// Pick a package for the next update, or drop the pick.
    TogglePackage(String),
    /// Select this Performance item.
    PerfSelect(String),
    /// Descendant processes for a performance item arrived.
    PerfActivityLoaded {
        key: String,
        result: Result<Vec<ProcessActivity>, String>,
    },
    /// Start or refresh the live HTTP feed for this selected local service.
    LiveRequestsStart {
        key: String,
        pid: u32,
        port: u16,
        started_at: i64,
    },
    /// A live HTTP feed snapshot arrived for a selected service.
    LiveRequestsLoaded {
        request_id: u64,
        key: String,
        result: LiveRequestSnapshot,
    },
    /// A stop request finished, or why the helper could not be stopped.
    LiveRequestsStopped(Result<(), String>),
    /// Stop the live HTTP feed.
    StopLiveRequests,
    /// Select the history window shown by the Performance graph.
    PerformanceRange(HistoryRange),
    /// Pause or resume Performance sampling.
    TogglePerformancePause,
    /// The local command draft's name changed.
    DraftName(String),
    /// The local command draft's working folder changed.
    DraftCwd(String),
    /// The local command draft's shell command changed.
    DraftShell(String),
    /// Save the local command draft in the folder.
    SaveLocal,
    /// Local commands were saved, or why they could not be.
    LocalSaved(Result<String, String>),
    /// Ask to remove this local command.
    AskRemoveLocal(String),
    /// A control of the screen itself.
    View(crate::services_view::ViewMsg),
}
