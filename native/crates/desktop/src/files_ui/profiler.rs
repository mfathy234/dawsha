//! The Files screen's .NET profiler status and captured results.

use dawsha_profiler::counters::CounterSample;
use dawsha_profiler::gcdump::HeapDiff;
use dawsha_profiler::model::{HeapInfo, ProfilerProcess, ProfilerStatus, TraceInfo};
use dawsha_profiler::{
    backend::{ProcessRow, RealBackend},
    host::threaded_parser,
    service::ProfilerService,
};
use std::sync::Arc;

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
    /// Frame label and inclusive time under the pointer in the flame chart.
    pub hovered_frame: Option<(String, f64)>,
    /// The latest heap comparison.
    pub heap_diff: Option<HeapDiff>,
    /// The latest agent question for the trace or heap comparison.
    pub ask_prompt: Option<String>,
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
    pub(crate) service: Option<Arc<ProfilerService>>,
}

impl ProfilerState {
    /// Applies counter data and reports whether the process is still being sampled.
    pub fn apply_counter_read(&mut self, read: dawsha_profiler::model::CounterRead) -> bool {
        self.counter_samples.extend(read.samples);
        self.counter_seq = self
            .counter_samples
            .last()
            .map_or(self.counter_seq, |sample| sample.seq);
        self.counters_running = read.running;
        if let Some(error) = read.error {
            self.message = Some(error);
        } else if !read.running {
            self.message = Some("The profiled process ended.".to_owned());
        }
        read.running
    }

    /// Stores a trace and its hot paths for the current view.
    pub fn apply_trace(&mut self, opened: dawsha_profiler::model::OpenTrace) {
        self.opened_trace = Some(opened.trace.id.clone());
        self.flame = Some(opened.flame.clone());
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
        self.refresh_ask_prompt();
    }

    /// Rebuilds the agent question after a process, trace, or heap comparison changes.
    pub fn refresh_ask_prompt(&mut self) {
        let target = self
            .selected_pid
            .and_then(|pid| self.processes.iter().find(|process| process.pid == pid))
            .map_or_else(
                || "the profiled process".to_string(),
                |process| process.name.clone(),
            );
        self.ask_prompt = cpu_prompt(&target, self.flame.as_ref())
            .or_else(|| heap_prompt(&target, self.heap_diff.as_ref()));
    }
}

fn cpu_prompt(
    target: &str,
    flame: Option<&dawsha_profiler::speedscope::FlameData>,
) -> Option<String> {
    let flame = flame.filter(|flame| !flame.hot.is_empty())?;
    let total = if flame.total_ms == 0.0 {
        1.0
    } else {
        flame.total_ms
    };
    let mut ordered = flame.hot.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| right.self_ms.total_cmp(&left.self_ms));
    let hotspots: Vec<crate::ask_agent::CpuHotspot<'_>> = ordered
        .into_iter()
        .take(crate::ask_agent::MAX_PROFILER_ROWS)
        .map(|spot| crate::ask_agent::CpuHotspot {
            name: &spot.name,
            self_percent: spot.self_ms / total * 100.0,
            total_percent: spot.total_ms / total * 100.0,
            source: None,
        })
        .collect();
    Some(crate::ask_agent::format_cpu_profile(target, &hotspots))
}

fn heap_prompt(target: &str, diff: Option<&HeapDiff>) -> Option<String> {
    let diff = diff?;
    let mut rows: Vec<_> = diff
        .rows
        .iter()
        .filter(|row| row.bytes_delta > 0 || row.count_delta > 0)
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.bytes_delta));
    let growth: Vec<crate::ask_agent::HeapGrowth<'_>> = rows
        .into_iter()
        .take(crate::ask_agent::MAX_PROFILER_ROWS)
        .map(|row| crate::ask_agent::HeapGrowth {
            kind: &row.name,
            size_delta: row.bytes_delta,
            count_delta: row.count_delta,
        })
        .collect();
    (!growth.is_empty())
        .then(|| crate::ask_agent::format_heap_profile(target, Some(diff.bytes_delta), &growth))
}

impl ProfilerState {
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
