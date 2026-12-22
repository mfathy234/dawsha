//! What the Services screen keeps for the person: the chosen project, the Run commands panel, the followed output and the menus.
//! The rules here are pure; the window's handlers are in `app::services_view_ui`.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

use dawsha_services::dev_ports::DevPort;
use dawsha_services::run_processes::RunSnapshot;
use dawsha_services::service_logs::{service_lines, LogRow, ServiceOutput};

/// The most log lines the Services screen shows.
pub const ROWS: usize = 400;

/// The id of the log list, so it can be kept at its end.
pub const LOG_SCROLL: &str = "services-log";

/// The Services screen's own state.
#[derive(Debug, Default)]
pub struct ViewState {
    /// The project the person chose; `None` until the screen was first opened.
    pub chosen: Option<String>,
    /// Whether the Run commands panel is open.
    pub runs_open: bool,
    /// The id of the command whose form is open.
    pub editing: Option<String>,
    /// The chosen package manager; empty detects it.
    pub manager: String,
    /// Whether the dependency check is shown in the Run commands panel.
    pub deps_open: bool,
    /// The dev port whose output is followed, by [`port_key`].
    pub followed: Option<String>,
    /// The run shown in the logs; empty shows every run of the project.
    pub run_filter: String,
    /// Whether following the output is paused.
    pub paused: bool,
    /// The log lines on screen.
    pub rows: Vec<LogRow>,
    /// What the pane says instead of lines.
    pub empty: String,
    /// The live request text of the followed port.
    pub feed: String,
    /// The outputs the rows were last made from, kept while paused.
    pub held: Vec<ServiceOutput>,
    /// The hash of what the rows were made from.
    pub stamp: u64,
    /// The earliest moment the rows are made again.
    pub rows_next: Option<Instant>,
    /// Whether the reader is away from the end of the log.
    pub scrolled_up: bool,
    /// The log line under the pointer.
    pub hover: Option<usize>,
    /// The open "Send to agent" list, and the line it was asked about.
    pub agent_menu: Option<Option<usize>>,
    /// Memory in MB and CPU percent of each listening process.
    pub usage: HashMap<u32, (f64, Option<f64>)>,
    /// Whether system and background ports are listed on the Ports page.
    pub all_ports: bool,
    /// The Performance list's filter words.
    pub filter: String,
    /// The Performance request status filter: 0 all, 1 2xx, 2 4xx, 3 5xx.
    pub status_filter: usize,
}

/// One dev port's identity: its process, port and start time.
pub fn port_key(port: &DevPort) -> String {
    format!(
        "{}-{}-{}",
        port.pid,
        port.port,
        port.started_at.unwrap_or(0)
    )
}

/// What the rows are made from: named outputs, the search words and the level.
pub struct Source<'a> {
    pub outputs: Vec<ServiceOutput>,
    pub query: &'a str,
    pub level: &'a str,
}

impl Source<'_> {
    /// A cheap stamp of the source, so unchanged output is not filtered again.
    pub fn stamp(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for output in &self.outputs {
            output.name.hash(&mut hasher);
            output.output.hash(&mut hasher);
        }
        self.query.hash(&mut hasher);
        self.level.hash(&mut hasher);
        hasher.finish()
    }

    /// The matching lines.
    pub fn rows(&self) -> Vec<LogRow> {
        service_lines(&self.outputs, self.query, self.level, ROWS)
    }
}

/// The outputs of a project's runs, or of the one chosen run.
pub fn run_outputs(runs: &[RunSnapshot], folder: &str, only: &str) -> Vec<ServiceOutput> {
    runs.iter()
        .filter(|run| run.folder == folder && (only.is_empty() || run.id == only))
        .map(|run| ServiceOutput {
            name: run.name.clone(),
            output: run.output.clone(),
        })
        .collect()
}

/// What the Services screen's controls send.
#[derive(Debug, Clone)]
pub enum ViewMsg {
    DismissNotice,
    PickProject(String),
    AddProject,
    ProjectPicked(Option<String>),
    ToggleRuns,
    Manager(String),
    RefreshRuns,
    AddCommand,
    EditCommand,
    CancelEdit,
    ToggleDeps,
    Follow(String),
    FollowContainer(String),
    ProjectOutput,
    RunFilter(String),
    ClearFilters,
    PauseFeed,
    LogScrolled(bool),
    HoverRow(Option<usize>),
    AskAgent(Option<usize>),
    CloseAgentMenu,
    AskSession(usize),
    AskNew(usize),
    OpenSession(usize),
    Usage(Vec<(u32, f64, Option<f64>)>),
    CopyAddress(String),
    ShowAllPorts(bool),
    PerfFilter(String),
    PerfStatus(usize),
    Http {
        ticket: u64,
        key: String,
        result: crate::live_requests::Snapshot,
    },
}
