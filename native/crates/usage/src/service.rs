//! The usage service: keeps the saved history, reads session files through the process's one follower ([`crate::follow`]), and answers the report, snapshot and export requests.
use crate::agent::{Agent, Project};
use crate::atomic::write_atomic;
use crate::csv::{
    build_usage_csv, export_file_name, export_window, CsvInput, ExportCost, ExportGrouping,
    ExportRange, ExportSession,
};
use crate::detail::{SessionDetail, UsageDetail};
use crate::history::{
    record_readings, sanitize_history, serialize_history, StatusReading, UsageHistory,
};
use crate::parse::UsageFile;
use crate::report::{build_usage_report, ReportInput, UsageReport};
use crate::scan::{scan_usage, Homes};
use crate::snapshot::{build_usage_snapshot, UsageSnapshot};
use crate::spend::{spend_totals, SpendLimit};
use crate::state::Keep;
use crate::time::{day_key, key_date, local_midnight};
use crate::window::{range_window, UsageRange};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The folder, beside the usage history, where the followers of session logs keep their state.
pub const STATE_FOLDER: &str = "log-state";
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

/// Reads the usage history and the agents' session folders, and builds what the app shows.
pub struct UsageService {
    history_path: PathBuf,
    history: UsageHistory,
    /// Where long session files keep how far they were read, beside the history.
    keep: Option<Keep>,
    last_saved: Option<PathBuf>,
}

impl UsageService {
    /// A service that keeps its history in `history_path`, and beside it, in [`STATE_FOLDER`], how
    /// far long session files were read. Nothing is read until `load`.
    pub fn new(history_path: PathBuf) -> Self {
        let keep = history_path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
            .map(|folder| Keep::in_dir(folder.join(STATE_FOLDER)));
        Self {
            history_path,
            history: UsageHistory::default(),
            keep,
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
        self.report_with_files(homes, range, now, projects).0
    }

    /// [`Self::report`], with the session files it was built from.
    pub fn report_with_files(
        &mut self,
        homes: &Homes,
        range: UsageRange,
        now: i64,
        projects: &[Project],
    ) -> (UsageReport, Vec<UsageFile>) {
        let since = range_window(range, now).start;
        let keep = self.keep.as_ref();
        let scan = scan_usage(homes, since, |candidate| {
            crate::follow::usage_file(candidate, keep)
        });
        let report = build_usage_report(&ReportInput {
            range,
            now,
            files: &scan.files,
            projects,
            history: &self.history,
            sources: scan.sources,
        });
        (report, scan.files)
    }

    /// The session files changed since `since`, with every message counted once.
    pub fn files(&self, homes: &Homes, since: i64) -> Vec<UsageFile> {
        let keep = self.keep.as_ref();
        scan_usage(homes, since, |candidate| {
            crate::follow::usage_file(candidate, keep)
        })
        .files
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
        let keep = self.keep.as_ref();
        let scan = scan_usage(homes, since, |candidate| {
            crate::follow::usage_file(candidate, keep)
        });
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
        let files = self.files(homes, export_since(request.range, now));
        let (sessions, costs) = export_rows(&files);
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

/// The rows of the export: each session's tokens by day and model, and what they cost at API prices by day.
/// A model with no price is named so, and adds no cost.
fn export_rows(files: &[UsageFile]) -> (Vec<ExportSession>, Vec<ExportCost>) {
    let mut sessions = Vec::new();
    let mut costs = Vec::new();
    for (at, file) in files.iter().enumerate() {
        if file.agent == Agent::Agy {
            continue;
        }
        let key = file
            .session_id
            .clone()
            .unwrap_or_else(|| format!("file-{at}"));
        let mut rows: BTreeMap<(String, String), UsageDetail> = BTreeMap::new();
        let mut days: BTreeMap<String, f64> = BTreeMap::new();
        for charge in file.charges.iter() {
            let day = day_key(charge.at);
            let usd = charge.usd();
            let model = match usd {
                None if !charge.model.is_empty() => format!("{} (no price)", charge.model),
                _ => charge.model.clone(),
            };
            if let Some(usd) = usd {
                *days.entry(day.clone()).or_insert(0.0) += usd;
            }
            let row = rows
                .entry((day.clone(), model.clone()))
                .or_insert_with(|| UsageDetail {
                    day,
                    model,
                    input: 0.0,
                    output: 0.0,
                    cache_read: 0.0,
                    cache_write: 0.0,
                });
            row.input += charge.tokens.input;
            row.output += charge.tokens.output;
            row.cache_read += charge.tokens.cache_read;
            row.cache_write += charge.tokens.write_short + charge.tokens.write_long;
        }
        if rows.is_empty() {
            continue;
        }
        costs.extend(days.into_iter().map(|(day, usd)| ExportCost {
            day,
            session_key: key.clone(),
            cwd: file.cwd.clone(),
            usd,
        }));
        sessions.push(ExportSession {
            key,
            detail: SessionDetail {
                agent: file.agent,
                session_id: file.session_id.clone(),
                cwd: file.cwd.clone(),
                rows: rows.into_values().collect(),
            },
        });
    }
    (sessions, costs)
}
