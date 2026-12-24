//! The usage service: keeps the saved history and a cache of parsed session files, and answers the report, snapshot and export requests.
use crate::agent::Project;
use crate::atomic::write_atomic;
use crate::csv::{
    build_usage_csv, export_file_name, export_window, CsvInput, ExportCost, ExportGrouping,
    ExportRange, ExportSession,
};
use crate::history::{
    record_readings, sanitize_history, serialize_history, StatusReading, UsageHistory,
};
use crate::parse::UsageFile;
use crate::report::{build_usage_report, ReportInput, UsageReport};
use crate::scan::{
    parse_detail_file, parse_usage_file, scan_usage, usage_candidates, Candidate, Homes,
};
use crate::snapshot::{build_usage_snapshot, UsageSnapshot};
use crate::spend::{spend_totals, SpendLimit};
use crate::time::{day_key, key_date, local_midnight};
use crate::window::{range_window, UsageRange};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const BOM: char = '\u{feff}';
const EXPORT_FAILED: &str = "Could not write the CSV file.";
const EXPORT_CHOICE: &str = "Choose a range and how to group the rows.";

/// A range and a grouping as the export asks for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportRequest {
    pub range: ExportRange,
    pub grouping: ExportGrouping,
}

impl ExportRequest {
    /// The request named by a range id and a grouping id; a message the user can read when either is not known.
    pub fn parse(range: &str, grouping: &str) -> Result<ExportRequest, String> {
        match (ExportRange::parse(range), ExportGrouping::parse(grouping)) {
            (Some(range), Some(grouping)) => Ok(ExportRequest { range, grouping }),
            _ => Err(EXPORT_CHOICE.to_string()),
        }
    }
}

struct Cached {
    mtime_ms: i64,
    size: u64,
    file: UsageFile,
}

/// The parsed file for a candidate, read again only when its modified time or size changed.
fn cached_file(cache: &mut HashMap<PathBuf, Cached>, candidate: &Candidate) -> Option<UsageFile> {
    if let Some(known) = cache
        .get(&candidate.path)
        .filter(|known| known.mtime_ms == candidate.mtime_ms && known.size == candidate.size)
    {
        return Some(known.file.clone());
    }
    let file = parse_usage_file(candidate)?;
    cache.insert(
        candidate.path.clone(),
        Cached {
            mtime_ms: candidate.mtime_ms,
            size: candidate.size,
            file: file.clone(),
        },
    );
    Some(file)
}

/// Reads the usage history and the agents' session folders, and builds what the app shows.
pub struct UsageService {
    history_path: PathBuf,
    history: UsageHistory,
    cache: HashMap<PathBuf, Cached>,
    last_saved: Option<PathBuf>,
}

impl UsageService {
    /// A service that keeps its history in `history_path`. Nothing is read until `load`.
    pub fn new(history_path: PathBuf) -> Self {
        Self {
            history_path,
            history: UsageHistory::default(),
            cache: HashMap::new(),
            last_saved: None,
        }
    }

    /// Reads the saved history; a missing or damaged file leaves it empty.
    pub fn load(&mut self) {
        self.history = fs::read(&self.history_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .map(|value| sanitize_history(&value))
            .unwrap_or_default();
    }

    /// The history as it stands.
    pub fn history(&self) -> &UsageHistory {
        &self.history
    }

    /// Adds the readings of a status line; true when the history changed, so the caller can save it.
    pub fn record_status(&mut self, readings: &[StatusReading]) -> bool {
        match record_readings(&self.history, readings) {
            Some(next) => {
                self.history = next;
                true
            }
            None => false,
        }
    }

    /// Writes the history to its file, replacing the old one in one step. The caller decides when to save; it should not do so on every reading.
    pub fn flush(&self) -> io::Result<()> {
        if let Some(parent) = self
            .history_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        write_atomic(
            &self.history_path,
            serialize_history(&self.history).to_string().as_bytes(),
        )
    }

    /// The usage report for a range, read from the agents' folders as they are now.
    pub fn report(
        &mut self,
        homes: &Homes,
        range: UsageRange,
        now: i64,
        projects: &[Project],
    ) -> UsageReport {
        let since = range_window(range, now).start;
        let cache = &mut self.cache;
        let scan = scan_usage(homes, since, |candidate| cached_file(cache, candidate));
        build_usage_report(&ReportInput {
            range,
            now,
            files: &scan.files,
            projects,
            history: &self.history,
            sources: scan.sources,
        })
    }

    /// The snapshot for today, with the spend in each project's limit window.
    pub fn snapshot(
        &mut self,
        homes: &Homes,
        now: i64,
        projects: &[Project],
        limits: &BTreeMap<String, SpendLimit>,
    ) -> UsageSnapshot {
        let since = range_window(UsageRange::Today, now).start;
        let cache = &mut self.cache;
        let scan = scan_usage(homes, since, |candidate| cached_file(cache, candidate));
        let mut snapshot = build_usage_snapshot(now, &scan.files, projects, &self.history);
        snapshot.spend = spend_totals(projects, limits, &self.history.costs, now);
        snapshot
    }

    /// Writes the CSV export into `folder` under its usual name, with a byte-order mark so spreadsheets read the text as UTF-8. Returns the file written.
    pub fn export(
        &mut self,
        homes: &Homes,
        folder: &Path,
        request: ExportRequest,
        now: i64,
        projects: &[Project],
    ) -> Result<PathBuf, String> {
        let path = folder.join(export_file_name(request.range, now));
        let csv = self.export_text(homes, request, now, projects);
        fs::write(&path, csv).map_err(|_| EXPORT_FAILED.to_string())?;
        self.last_saved = Some(path.clone());
        Ok(path)
    }

    /// Writes the CSV export to the file the user chose in a save dialog, replacing it in one step.
    pub fn export_to(
        &mut self,
        homes: &Homes,
        path: &Path,
        request: ExportRequest,
        now: i64,
        projects: &[Project],
    ) -> Result<(), String> {
        let csv = self.export_text(homes, request, now, projects);
        write_atomic(path, csv.as_bytes()).map_err(|_| EXPORT_FAILED.to_string())?;
        self.last_saved = Some(path.to_path_buf());
        Ok(())
    }

    fn export_text(
        &self,
        homes: &Homes,
        request: ExportRequest,
        now: i64,
        projects: &[Project],
    ) -> String {
        let since = export_since(request.range, now);
        let sessions = read_export_sessions(homes, since);
        let costs = self.export_costs();
        let csv = build_usage_csv(&CsvInput {
            now,
            range: request.range,
            grouping: request.grouping,
            projects,
            sessions: &sessions,
            costs: &costs,
        });
        format!("{BOM}{csv}")
    }

    /// True only for the file the last export wrote; any other path is refused.
    pub fn reveal_export(&self, path: &Path) -> bool {
        self.last_saved.as_deref() == Some(path)
    }

    fn export_costs(&self) -> Vec<ExportCost> {
        self.history
            .costs
            .iter()
            .map(|(key, cost)| ExportCost {
                day: day_key(cost.at),
                session_key: key.clone(),
                cwd: cost.cwd.clone(),
                usd: cost.usd,
            })
            .collect()
    }
}

/// The first millisecond of the range's first day; 0 when the range has no start.
fn export_since(range: ExportRange, now: i64) -> i64 {
    export_window(range, now)
        .from
        .as_deref()
        .and_then(key_date)
        .and_then(local_midnight)
        .unwrap_or(0)
}

fn read_export_sessions(homes: &Homes, since: i64) -> Vec<ExportSession> {
    usage_candidates(homes, since)
        .iter()
        .filter_map(|candidate| {
            let detail = parse_detail_file(candidate).filter(|detail| !detail.rows.is_empty())?;
            let key = detail.session_id.clone().or_else(|| {
                candidate
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })?;
            Some(ExportSession { key, detail })
        })
        .collect()
}
