//! The Files screen's .NET profiler status and captured results.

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
    /// A profiler operation is in progress.
    pub busy: bool,
    /// Live counter sampling is active.
    pub counters_running: bool,
    /// A status or error from a profiler action.
    pub message: Option<String>,
    pub(crate) service: Option<Arc<ProfilerService>>,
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
