//! The request layer in front of the profiler service: cleans what a window sends, refuses folders that are not projects, and names exports.
//! The save dialog stays with the caller, which passes the chosen path in.

use crate::model::{HeapInfo, OpenTrace, ProfilerProcess, SourceSpot};
use crate::service::{ExportKind, ProfilerService};
use crate::source::resolve_source;
use std::path::Path;
use std::sync::Arc;

/// The message for a folder that is not one of the app's projects.
pub const NOT_PROJECT: &str = "This folder is not one of your projects.";
const TEXT_LIMIT: usize = 200;

/// Text a window sends, cut to the length the app accepts.
pub fn clean_text(value: &str) -> String {
    value.chars().take(TEXT_LIMIT).collect()
}

/// A process id a window sends; anything that is not a valid id becomes 0, which the service refuses.
pub fn clean_pid(value: Option<i64>) -> u32 {
    value.and_then(|pid| u32::try_from(pid).ok()).unwrap_or(0)
}

/// `hot` exports the hot spots; anything else exports the trace file.
pub fn export_kind(what: &str) -> ExportKind {
    if what == "hot" {
        ExportKind::Hot
    } else {
        ExportKind::Trace
    }
}

/// The title and the default file name of a save dialog for an export.
pub fn export_dialog(id: &str, kind: ExportKind) -> (&'static str, String) {
    match kind {
        ExportKind::Hot => ("Export hot spots", format!("{id}.csv")),
        ExportKind::Trace => ("Export trace", format!("{id}.speedscope.json")),
    }
}

/// The handlers the window calls. Each one checks its folder against the app's projects first.
pub struct Commands {
    service: ProfilerService,
    known: Arc<dyn Fn(&str) -> bool + Send + Sync>,
}

impl Commands {
    /// Wraps a service. `known` says whether a folder is one of the app's projects.
    pub fn new(service: ProfilerService, known: Arc<dyn Fn(&str) -> bool + Send + Sync>) -> Self {
        Self { service, known }
    }

    /// The service the handlers drive.
    pub fn service(&self) -> &ProfilerService {
        &self.service
    }

    fn check(&self, folder: &str) -> Result<(), String> {
        if (self.known)(folder) {
            Ok(())
        } else {
            Err(NOT_PROJECT.to_owned())
        }
    }

    /// The processes, when the folder is a project.
    pub fn processes(&self, folder: &str) -> Result<Vec<ProfilerProcess>, String> {
        self.check(folder)?;
        self.service.processes()
    }

    /// Starts a recording, when the folder is a project.
    pub fn record_start(&self, folder: &str, pid: u32, name: &str) -> Result<(), String> {
        self.check(folder)?;
        self.service.record_start(pid, &clean_text(name))
    }

    /// Where a profiled frame's method is in the project, or `None` when the folder is not a project or the method is not there.
    pub fn resolve_source(&self, folder: &str, frame: &str) -> Option<SourceSpot> {
        if !(self.known)(folder) {
            return None;
        }
        resolve_source(Path::new(folder), &clean_text(frame))
    }

    /// Opens a trace by id.
    pub fn open_trace(&self, id: &str) -> Result<OpenTrace, String> {
        self.service.open_trace(&clean_text(id))
    }

    /// Takes a heap snapshot with a cleaned name.
    pub fn heap_take(&self, pid: u32, name: &str) -> Result<HeapInfo, String> {
        self.service.heap_take(pid, &clean_text(name))
    }

    /// Writes an export to the path the person chose; `None` means they closed the dialog.
    pub fn export(&self, id: &str, kind: ExportKind, target: Option<&Path>) -> Result<(), String> {
        let Some(target) = target else {
            return Err("Export cancelled.".to_owned());
        };
        self.service.export_to(&clean_text(id), kind, target)
    }
}
