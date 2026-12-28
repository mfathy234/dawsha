//! The Work page's state and messages: the period, the tab, the search and project filter, the last report and the
//! ticket being edited.

use crate::work_load::{WorkLoad, WorkRead};
use crate::work_notes::TicketNotes;
use dawsha_recap::work_dashboard::WorkPeriod;
use dawsha_recap::work_recap::TodayRecap;
use dawsha_recap::work_summary::{format_work_summary, period_label, SummaryOptions};
use std::collections::BTreeSet;
use std::time::Instant;

/// The sentence shown when the history cannot be read.
pub const READ_FAILED: &str = "Could not read your work history. Try refreshing.";
/// The sentence shown while the first read runs.
pub const READING: &str = "Reading your work history…";
/// The sentence shown when a session cannot be opened.
pub const OPEN_FAILED: &str = "Could not open this item. Its project may no longer be available.";
/// The id of the search field.
pub const SEARCH_ID: &str = "work-search";
/// The id of the ticket name field.
pub const NAME_ID: &str = "work-ticket-name";

/// The page tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkMode {
    #[default]
    Sessions,
    Tickets,
    Pulls,
    Scheduled,
    Releases,
}

/// The ticket editor that is open, with what was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketEdit {
    pub key: String,
    pub name: String,
    pub link: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WorkState {
    pub period: WorkPeriod,
    /// Periods back from now: 0 is now, -1 the one before.
    pub offset: i64,
    pub mode: WorkMode,
    /// The last report of the shown period.
    pub read: Option<WorkRead>,
    /// Today's recap, kept when a later read of it fails.
    pub recap: Option<TodayRecap>,
    pub loading: bool,
    pub error: Option<&'static str>,
    /// Only the answer to the latest read is used.
    pub request: u64,
    pub read_at: Option<Instant>,
    pub search: String,
    pub project: Option<String>,
    /// The chosen project's name, so it can be removed in a period without its work.
    pub project_label: String,
    pub edit: Option<TicketEdit>,
    /// The tickets whose sessions are unfolded.
    pub unfolded: BTreeSet<String>,
    /// The result of the last copy: true when it worked, and when it was made.
    pub copied: Option<(bool, Instant)>,
}

impl Default for WorkState {
    fn default() -> Self {
        Self {
            period: WorkPeriod::Today,
            offset: 0,
            mode: WorkMode::default(),
            read: None,
            recap: None,
            loading: false,
            error: None,
            request: 0,
            read_at: None,
            search: String::new(),
            project: None,
            project_label: String::new(),
            edit: None,
            unfolded: BTreeSet::new(),
            copied: None,
        }
    }
}

/// What the person does on the Work page.
#[derive(Debug, Clone)]
pub enum WorkMsg {
    Period(WorkPeriod),
    Step(i64),
    Mode(WorkMode),
    Refresh,
    Loaded {
        request: u64,
        load: Box<WorkLoad>,
    },
    Search(String),
    ClearSearch,
    Project(Option<String>),
    CopySummary,
    CopyRecap,
    Copied(bool),
    DismissCopied,
    /// Open the session of this item.
    Open(String),
    Edit(String),
    CancelEdit,
    Name(String),
    Link(String),
    Save,
    Clear,
    Unfold(String),
    OpenLink(String),
}

impl WorkState {
    /// The shown period cut at `now`: the report's own range.
    pub fn window(&self, now: i64) -> Option<(i64, i64)> {
        let report = &self.read.as_ref()?.report;
        Some((report.start, report.end.min(now)))
    }

    /// The header's name for the shown period.
    pub fn period_name(&self) -> String {
        let shown = self
            .read
            .as_ref()
            .map(|read| (read.report.start, read.report.end));
        period_label(self.period, self.offset, shown)
    }

    /// The text "Copy summary" puts on the clipboard; None while there is nothing settled to copy.
    pub fn summary_text(&self, notes: &TicketNotes, now: i64) -> Option<String> {
        if self.loading {
            return None;
        }
        let report = &self.read.as_ref()?.report;
        let options = SummaryOptions {
            now,
            period_label: &self.period_name(),
            tickets_tab: self.mode == WorkMode::Tickets,
            query: &self.search,
            project_id: self.project.as_deref(),
        };
        Some(format_work_summary(report, options, |key| notes.get(key)))
    }
}
