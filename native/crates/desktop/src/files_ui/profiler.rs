//! The Files screen's .NET profiler status and captured results.

use dawsha_profiler::counters::CounterSample;
use dawsha_profiler::gcdump::HeapDiff;
use dawsha_profiler::model::{
    HeapInfo, ProfilerProcess, ProfilerStatus, ProfilerToolName, TraceInfo,
};
use dawsha_profiler::{
    backend::{ProcessRow, RealBackend},
    host::threaded_parser,
    service::ProfilerService,
};
use std::sync::Arc;

/// The views of the profiler's document over the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilerTab {
    Counters,
    Flame,
    Hot,
    Heap,
}

/// The column the hot spots are sorted by, largest or first name on top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HotSort {
    #[default]
    SelfTime,
    Total,
    Name,
}

/// A profiler action that is still running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilerWork {
    Record,
    Stop,
    Heap,
    Install(ProfilerToolName),
}

/// A question the profiler is waiting on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilerConfirm {
    Discard,
    Install(ProfilerToolName),
}

/// Counter samples kept for the charts: one a second for a minute.
pub const COUNTER_POINTS: usize = 60;

/// Profiler data shown in the Files screen.
#[derive(Default)]
pub struct ProfilerState {
    /// Installed .NET diagnostics tools, when checked.
    pub status: Option<ProfilerStatus>,
    /// Available .NET processes.
    pub processes: Vec<ProfilerProcess>,
    /// Selected process id.
    pub selected_pid: Option<u32>,
    /// Saved trace recordings.
    pub traces: Vec<TraceInfo>,
    /// Saved heap snapshots.
    pub heaps: Vec<HeapInfo>,
    /// The latest hot paths in the opened trace.
    pub hot_paths: Vec<String>,
    /// The latest live counter samples.
    pub counter_samples: Vec<CounterSample>,
    /// Sequence number of the newest counter sample read.
    pub counter_seq: u64,
    /// The opened trace id, when a trace is shown.
    pub opened_trace: Option<String>,
    /// Call tree for the currently opened trace.
    pub flame: Option<dawsha_profiler::speedscope::FlameData>,
    /// The frame the flame graph is zoomed to.
    pub flame_root: usize,
    /// The frame picked in the flame graph.
    pub flame_selected: Option<usize>,
    /// Frames whose name holds these words stay bright.
    pub flame_search: String,
    /// Frame label and inclusive time under the pointer in the flame chart.
    pub hovered_frame: Option<(String, f64)>,
    /// The latest heap comparison.
    pub heap_diff: Option<HeapDiff>,
    /// Snapshot ids used by the current comparison.
    pub heap_diff_ids: Option<(String, String)>,
    /// A profiler operation is in progress.
    pub busy: bool,
    /// Live counter sampling is active.
    pub counters_running: bool,
    /// Next due time for live counter sampling.
    pub counter_due: Option<std::time::Instant>,
    /// Whether a counter read task is already running.
    pub counter_read_pending: bool,
    /// A status or error from a profiler action.
    pub message: Option<String>,
    /// The folder the lists were last read for.
    pub loaded_folder: Option<String>,
    /// The view shown over the editor, when the document is open.
    pub stage: Option<ProfilerTab>,
    /// Whether the process list is open.
    pub target_open: bool,
    /// The action running now.
    pub work: Option<ProfilerWork>,
    /// The question being asked.
    pub confirm: Option<ProfilerConfirm>,
    /// Live counters are paused by the person.
    pub paused: bool,
    /// A counter start has not answered yet.
    pub counters_starting: bool,
    /// Why the live counters stopped.
    pub counters_note: Option<String>,
    /// Counters were stopped because Files was left, and start again on return.
    pub resume_counters: bool,
    /// Compare the last two snapshots when the lists come back.
    pub compare_latest: bool,
    /// Order of the hot spot table.
    pub sort: HotSort,
    pub(crate) service: Option<Arc<ProfilerService>>,
}

impl ProfilerState {
    /// Applies counter data and reports whether the process is still being sampled.
    pub fn apply_counter_read(&mut self, read: dawsha_profiler::model::CounterRead) -> bool {
        self.counter_samples.extend(read.samples);
        let excess = self.counter_samples.len().saturating_sub(COUNTER_POINTS);
        self.counter_samples.drain(..excess);
        self.counter_seq = self
            .counter_samples
            .last()
            .map_or(self.counter_seq, |sample| sample.seq);
        self.counters_running = read.running;
        if let Some(error) = read.error {
            self.counters_note = Some(format!("Counters stopped: {error}"));
        } else if !read.running {
            self.counters_note = Some("The process ended.".to_owned());
        }
        read.running
    }

    /// Stores a trace and its hot paths for the current view.
    pub fn apply_trace(&mut self, opened: dawsha_profiler::model::OpenTrace) {
        self.opened_trace = Some(opened.trace.id.clone());
        self.flame = Some(opened.flame.clone());
        self.flame_root = 0;
        self.flame_selected = None;
        self.flame_search.clear();
        self.hot_paths = opened
            .flame
            .hot
            .into_iter()
            .map(|spot| {
                format!(
                    "{} · {:.1} ms self · {:.1} ms total",
                    spot.name, spot.self_ms, spot.total_ms
                )
            })
            .collect();
        if !self.traces.iter().any(|trace| trace.id == opened.trace.id) {
            self.traces.insert(0, opened.trace);
        }
    }
}

impl ProfilerState {
    /// The picked process.
    pub fn selected(&self) -> Option<&ProfilerProcess> {
        self.processes
            .iter()
            .find(|process| Some(process.pid) == self.selected_pid)
    }

    /// Whether a tool answered the last check.
    pub fn has_tool(&self, tool: ProfilerToolName) -> bool {
        self.status.as_ref().is_some_and(|status| {
            status
                .tools
                .iter()
                .any(|(name, installed)| *name == tool && *installed)
        })
    }

    /// Whether the counters view is open and nothing keeps it from collecting.
    pub fn wants_counters(&self) -> bool {
        self.stage == Some(ProfilerTab::Counters)
            && !self.paused
            && !self.counters_running
            && !self.counters_starting
            && self.selected().is_some()
            && self.has_tool(ProfilerToolName::DotnetCounters)
    }

    /// Creates a profiler service on first use with the platform process table.
    pub fn service(&mut self) -> Arc<ProfilerService> {
        if let Some(service) = &self.service {
            return Arc::clone(service);
        }
        let backend = RealBackend::new(
            Arc::new(|| {
                let table = dawsha_services::process_table::read_native_table()
                    .map_err(|_| "Could not read the running processes.".to_owned())?;
                Ok(table
                    .into_iter()
                    .map(|row| ProcessRow {
                        pid: row.pid,
                        name: row.name,
                        command: row.command,
                        run: None,
                        port: None,
                    })
                    .collect())
            }),
            std::process::id(),
        );
        // The native app keeps its own data folder, apart from the Electron app's.
        let data_dir = dawsha_supervisor::paths::data_dir().join("profiler");
        let service = Arc::new(ProfilerService::new(
            Arc::new(backend),
            data_dir,
            Arc::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| {
                        i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
                    })
            }),
            threaded_parser(),
        ));
        self.service = Some(Arc::clone(&service));
        service
    }
}
