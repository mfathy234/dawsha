//! The work report service: the indexed sessions (cached for a few seconds), their exact active spans, and today's recap with each session's git changes.

use crate::work_commits::work_commits;
use crate::work_dashboard::{
    aggregate_work, shift_anchor, work_window, Window, WorkPeriod, WorkReport,
};
use crate::work_items::{session_work_items, WorkSession};
use crate::work_recap::{RecapChange, WorkRecapData};
use crate::work_spans::WorkSpanReader;
use crate::work_worktrees::{main_checkout_of, WorkProject};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// How long an indexed snapshot is reused before the sources are read again.
const TTL_MS: i64 = 10_000;

/// Reads the indexed sessions of the projects from `since` (milliseconds) onwards.
pub type SourceReader =
    Box<dyn Fn(&[WorkProject], i64) -> Result<Vec<WorkSession>, String> + Send + Sync>;

struct Cached {
    key: String,
    at: i64,
    sessions: Arc<Vec<WorkSession>>,
}

/// Builds the work report and today's recap. Nothing is read until the first request.
pub struct WorkService {
    sources: SourceReader,
    cached: Mutex<Option<Cached>>,
    spans: WorkSpanReader,
}

impl WorkService {
    /// A service that reads the indexed sessions with `sources`.
    pub fn new(
        sources: impl Fn(&[WorkProject], i64) -> Result<Vec<WorkSession>, String>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        Self {
            sources: Box::new(sources),
            cached: Mutex::new(None),
            spans: WorkSpanReader::new(),
        }
    }

    /// The same service, keeping in `folder` how far long transcripts were read, so a restart of
    /// the app does not read them again from their start.
    pub fn with_state_dir(mut self, folder: std::path::PathBuf) -> Self {
        self.spans = WorkSpanReader::new().with_keep(dawsha_usage::state::Keep::in_dir(folder));
        self
    }

    /// The report for `period`, shifted by `offset` periods, as of now.
    pub fn report(
        &self,
        period: WorkPeriod,
        projects: &[WorkProject],
        offset: i64,
    ) -> Result<WorkReport, String> {
        self.report_at(now_ms(), period, projects, offset)
    }

    /// The report for `period`, shifted by `offset` periods, as of `now` (milliseconds).
    pub fn report_at(
        &self,
        now: i64,
        period: WorkPeriod,
        projects: &[WorkProject],
        offset: i64,
    ) -> Result<WorkReport, String> {
        Ok(self.load(now, period, projects, offset)?.0)
    }

    /// Today's report with the git changes of each session, read by `changes_of(folder, branch, start, end)`.
    pub fn recap(
        &self,
        projects: &[WorkProject],
        changes_of: impl Fn(&str, Option<&str>, i64, i64) -> RecapChange,
    ) -> Result<WorkRecapData, String> {
        self.recap_at(now_ms(), projects, changes_of)
    }

    /// Today's report as of `now` (milliseconds), with the git changes of each session.
    pub fn recap_at(
        &self,
        now: i64,
        projects: &[WorkProject],
        changes_of: impl Fn(&str, Option<&str>, i64, i64) -> RecapChange,
    ) -> Result<WorkRecapData, String> {
        let (report, owners) = self.load(now, WorkPeriod::Today, projects, 0)?;
        let folders: HashMap<&str, &str> = projects
            .iter()
            .map(|project| (project.id.as_str(), project.folder.as_str()))
            .collect();
        let mut changes = HashMap::new();
        for item in &report.items {
            let owner = owners.get(&item.id).unwrap_or(&item.project_id);
            if let Some(folder) = folders.get(owner.as_str()) {
                let change = changes_of(
                    folder,
                    item.branch.as_deref(),
                    item.started_at,
                    item.ended_at,
                );
                changes.insert(item.id.clone(), change);
            }
        }
        Ok(WorkRecapData { report, changes })
    }

    /// The report plus the project each counted session belongs to, keyed by item id.
    fn load(
        &self,
        now: i64,
        period: WorkPeriod,
        projects: &[WorkProject],
        offset: i64,
    ) -> Result<(WorkReport, HashMap<String, String>), String> {
        let anchor = shift_anchor(period, now, offset);
        // The week counts too when it straddles the month boundary.
        let since = work_window(WorkPeriod::Month, anchor)
            .start
            .min(work_window(WorkPeriod::Week, anchor).start);
        let indexed = self.indexed(now, projects, since)?;
        let Window { start, end } = work_window(period, anchor);
        let sessions: Vec<WorkSession> = indexed
            .iter()
            .filter(|session| {
                let at = session.ended_at();
                at >= start && at < end && at <= now
            })
            .filter_map(|session| self.with_spans(session))
            .collect();
        let owners = sessions
            .iter()
            .map(|session| (session.key(), session.project_id.clone()))
            .collect();
        let items = session_work_items(&sessions, projects, git_commits, main_checkout_of);
        Ok((aggregate_work(&items, period, now, anchor), owners))
    }

    /// The session with its spans read from its transcript; None when the transcript cannot be read, so it is left out.
    fn with_spans(&self, session: &WorkSession) -> Option<WorkSession> {
        match &session.source_path {
            Some(path) => self
                .spans
                .read(path, session.agent)
                .ok()
                .map(|spans| WorkSession {
                    active_spans: Some(spans.to_vec()),
                    ..session.clone()
                }),
            None => Some(session.clone()),
        }
    }

    fn indexed(
        &self,
        now: i64,
        projects: &[WorkProject],
        since: i64,
    ) -> Result<Arc<Vec<WorkSession>>, String> {
        let key = format!("{projects:?}|{since}");
        let mut cached = lock(&self.cached);
        if let Some(entry) = cached.as_ref() {
            if entry.key == key && now - entry.at < TTL_MS {
                return Ok(entry.sessions.clone());
            }
        }
        *cached = None;
        let sessions = Arc::new((self.sources)(projects, since)?);
        *cached = Some(Cached {
            key,
            at: now,
            sessions: sessions.clone(),
        });
        Ok(sessions)
    }
}

fn git_commits(folder: &str, branch: Option<&str>, start: i64, end: i64) -> Vec<String> {
    work_commits(Path::new(folder), branch, start, end)
}

fn lock(cached: &Mutex<Option<Cached>>) -> MutexGuard<'_, Option<Cached>> {
    cached
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .unwrap_or(0)
}
