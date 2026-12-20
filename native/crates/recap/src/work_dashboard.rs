//! The work dashboard's model: what a session counts as, the local calendar periods it falls in, and the totals per day and project.

use chrono::{Datelike, Days, Months, NaiveDate};
use dawsha_agents::scan::Agent;
use dawsha_usage::time::{date_key, day_key, local_at, local_midnight, local_ms};

/// How far back the period can be stepped, in days (about ten years).
pub const MAX_STEPS_BACK: i64 = 3650;

/// What a session was for, as the dashboard labels it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkType {
    Feature,
    Bug,
    Other,
    Conversation,
}

impl WorkType {
    /// The lower-case name the report uses.
    pub fn key(self) -> &'static str {
        match self {
            WorkType::Feature => "feature",
            WorkType::Bug => "bug",
            WorkType::Other => "other",
            WorkType::Conversation => "conversation",
        }
    }

    /// How strongly a session says what its ticket is: a fix outranks a feature, which outranks other work.
    pub fn weight(self) -> u8 {
        match self {
            WorkType::Bug => 3,
            WorkType::Feature => 2,
            WorkType::Other => 1,
            WorkType::Conversation => 0,
        }
    }
}

/// The period the dashboard shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkPeriod {
    Today,
    Week,
    Month,
}

/// How many sessions there are of each type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorkCounts {
    pub feature: usize,
    pub bug: usize,
    pub other: usize,
    pub conversation: usize,
}

impl WorkCounts {
    /// The count for one type.
    pub fn get(&self, kind: WorkType) -> usize {
        match kind {
            WorkType::Feature => self.feature,
            WorkType::Bug => self.bug,
            WorkType::Other => self.other,
            WorkType::Conversation => self.conversation,
        }
    }

    /// Counts one more session of this type.
    pub fn bump(&mut self, kind: WorkType) {
        match kind {
            WorkType::Feature => self.feature += 1,
            WorkType::Bug => self.bug += 1,
            WorkType::Other => self.other += 1,
            WorkType::Conversation => self.conversation += 1,
        }
    }
}

/// One agent session that did work in the period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkItem {
    pub id: String,
    pub title: String,
    pub project_id: String,
    pub project: String,
    /// The folder name of the git worktree the session ran in, when it is not the project folder.
    pub worktree: Option<String>,
    pub kind: WorkType,
    pub agent: Agent,
    pub branch: Option<String>,
    pub ticket: Option<String>,
    pub started_at: i64,
    pub ended_at: i64,
    /// When the work was active; without them, the whole start-to-end span counts.
    pub spans: Option<Vec<(i64, i64)>>,
}

/// The sessions of one project in the period, with the time they were active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectWork {
    pub project_id: String,
    pub project: String,
    pub counts: WorkCounts,
    pub total: usize,
    pub duration_ms: i64,
}

/// The sessions counted on one local day, keyed `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayWork {
    pub key: String,
    pub counts: WorkCounts,
    pub total: usize,
}

/// The counted sessions of one period, newest first, with their totals per project and per day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkReport {
    pub period: WorkPeriod,
    /// The shown period: `[start, end)` in milliseconds, at local midnight.
    pub start: i64,
    pub end: i64,
    pub total: usize,
    pub counts: WorkCounts,
    pub items: Vec<WorkItem>,
    pub projects: Vec<ProjectWork>,
    pub buckets: Vec<DayWork>,
}

/// A period in milliseconds: `start` inclusive, `end` exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub start: i64,
    pub end: i64,
}

/// Whether the branch's first path part is one of the names, as in `fix/123`.
fn branch_is(branch: Option<&str>, names: &[&str]) -> bool {
    let Some(branch) = branch else {
        return false;
    };
    let lower = branch.to_ascii_lowercase();
    lower
        .split_once('/')
        .is_some_and(|(head, _)| names.contains(&head))
}

/// Whether a commit subject starts with `word:` or `word(`, in any case.
fn subject_is(commits: &[&str], word: &str) -> bool {
    commits.iter().any(|commit| {
        commit
            .to_ascii_lowercase()
            .strip_prefix(word)
            .is_some_and(|rest| rest.starts_with(':') || rest.starts_with('('))
    })
}

/// Bug when the branch or a commit says fix, feature when it says feat, other when there are commits, else a conversation.
pub fn classify_work(branch: Option<&str>, commits: &[&str]) -> WorkType {
    if branch_is(branch, &["fix", "bugfix", "hotfix", "bug"]) || subject_is(commits, "fix") {
        WorkType::Bug
    } else if branch_is(branch, &["feature", "feat"]) || subject_is(commits, "feat") {
        WorkType::Feature
    } else if commits.is_empty() {
        WorkType::Conversation
    } else {
        WorkType::Other
    }
}

/// The first number in the branch name that stands alone between slashes or dashes, as `#123`.
pub fn ticket_from_branch(branch: Option<&str>) -> Option<String> {
    let text = branch?;
    let bytes = text.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        if !bytes[start].is_ascii_digit() {
            start += 1;
            continue;
        }
        let end = start
            + bytes[start..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
        let before_ok = start == 0 || matches!(bytes[start - 1], b'/' | b'-');
        let after_ok = end == bytes.len() || matches!(bytes[end], b'/' | b'-');
        if before_ok && after_ok {
            return Some(format!("#{}", &text[start..end]));
        }
        start = end;
    }
    None
}

/// The local date a millisecond timestamp falls on.
pub fn date_at(ms: i64) -> NaiveDate {
    local_at(ms).date_naive()
}

/// The start of a local day in milliseconds; an hour later when midnight does not exist that day.
fn midnight(date: NaiveDate) -> i64 {
    local_midnight(date)
        .or_else(|| date.and_hms_opt(1, 0, 0).and_then(local_ms))
        .unwrap_or(0)
}

fn add_days(date: NaiveDate, days: i64) -> Option<NaiveDate> {
    let step = Days::new(days.unsigned_abs());
    if days >= 0 {
        date.checked_add_days(step)
    } else {
        date.checked_sub_days(step)
    }
}

fn add_months(date: NaiveDate, months: i64) -> Option<NaiveDate> {
    let step = Months::new(u32::try_from(months.unsigned_abs()).ok()?);
    if months >= 0 {
        date.checked_add_months(step)
    } else {
        date.checked_sub_months(step)
    }
}

/// The calendar period that contains `now`: today, the Monday-to-Sunday week, or the month, in local time.
pub fn work_window(period: WorkPeriod, now: i64) -> Window {
    let today = date_at(now);
    let start = match period {
        WorkPeriod::Today => today,
        WorkPeriod::Week => {
            add_days(today, -i64::from(today.weekday().num_days_from_monday())).unwrap_or(today)
        }
        WorkPeriod::Month => today.with_day(1).unwrap_or(today),
    };
    let end = match period {
        WorkPeriod::Today => add_days(start, 1),
        WorkPeriod::Week => add_days(start, 7),
        WorkPeriod::Month => add_months(start, 1),
    }
    .unwrap_or(start);
    Window {
        start: midnight(start),
        end: midnight(end),
    }
}

/// A moment inside the period `offset` steps from now; negative is the past, and nothing is later than now.
pub fn shift_anchor(period: WorkPeriod, now: i64, offset: i64) -> i64 {
    let steps = offset.clamp(-MAX_STEPS_BACK, 0);
    if steps == 0 {
        return now;
    }
    let date = date_at(now);
    let shifted = match period {
        WorkPeriod::Today => add_days(date, steps),
        WorkPeriod::Week => add_days(date, steps.saturating_mul(7)),
        WorkPeriod::Month => date.with_day(1).and_then(|first| add_months(first, steps)),
    };
    shifted
        .and_then(|day| day.and_hms_opt(12, 0, 0))
        .and_then(local_ms)
        .unwrap_or(now)
}

/// Active time of an item inside `[start, end)`: the overlap of its active spans with the window.
pub fn active_ms(item: &WorkItem, start: i64, end: i64) -> i64 {
    let whole = [(item.started_at, item.ended_at)];
    let spans: &[(i64, i64)] = match &item.spans {
        Some(spans) if !spans.is_empty() => spans,
        _ => &whole,
    };
    spans
        .iter()
        .map(|(from, to)| (to.min(&end) - from.max(&start)).max(0))
        .sum()
}

fn empty_days(window: Window) -> Vec<DayWork> {
    let mut days = Vec::new();
    let mut day = date_at(window.start);
    while midnight(day) < window.end {
        days.push(DayWork {
            key: date_key(day),
            counts: WorkCounts::default(),
            total: 0,
        });
        match day.succ_opt() {
            Some(next) => day = next,
            None => break,
        }
    }
    days
}

fn project_row<'a>(projects: &'a mut Vec<ProjectWork>, item: &WorkItem) -> &'a mut ProjectWork {
    let at = match projects
        .iter()
        .position(|row| row.project_id == item.project_id)
    {
        Some(at) => at,
        None => {
            projects.push(ProjectWork {
                project_id: item.project_id.clone(),
                project: item.project.clone(),
                counts: WorkCounts::default(),
                total: 0,
                duration_ms: 0,
            });
            projects.len() - 1
        }
    };
    &mut projects[at]
}

/// Counts the period that contains `anchor` (now by default); nothing after `now` counts, and each item counts on its last activity day.
pub fn aggregate_work(input: &[WorkItem], period: WorkPeriod, now: i64, anchor: i64) -> WorkReport {
    let window = work_window(period, anchor);
    let mut items: Vec<WorkItem> = input
        .iter()
        .filter(|item| {
            item.ended_at >= window.start && item.ended_at < window.end && item.ended_at <= now
        })
        .cloned()
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.ended_at));
    let mut counts = WorkCounts::default();
    let mut buckets = empty_days(window);
    let mut projects: Vec<ProjectWork> = Vec::new();
    for item in &items {
        counts.bump(item.kind);
        let row = project_row(&mut projects, item);
        row.counts.bump(item.kind);
        row.total += 1;
        row.duration_ms += active_ms(item, window.start, window.end.min(now));
        let key = day_key(item.ended_at);
        if let Some(day) = buckets.iter_mut().find(|day| day.key == key) {
            day.counts.bump(item.kind);
            day.total += 1;
        }
    }
    projects.sort_by(|a, b| {
        b.total
            .cmp(&a.total)
            .then_with(|| a.project.cmp(&b.project))
    });
    WorkReport {
        period,
        start: window.start,
        end: window.end,
        total: items.len(),
        counts,
        items,
        projects,
        buckets,
    }
}
