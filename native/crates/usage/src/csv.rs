//! The usage CSV export: the ranges and groupings it offers, the cell quoting, and the rows built from the per-day detail.
use crate::agent::{project_key_for, Agent, Project};
use crate::detail::SessionDetail;
use crate::time::{date_key, day_key, local_at};
use chrono::{Datelike, Days, Months};
use std::collections::{BTreeMap, BTreeSet};

/// The ranges the export offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportRange {
    Today,
    Week,
    Month,
    LastMonth,
    All,
}

impl ExportRange {
    /// The range named by its id (`today`, `week`, `month`, `lastMonth`, `all`).
    pub fn parse(name: &str) -> Option<ExportRange> {
        match name {
            "today" => Some(ExportRange::Today),
            "week" => Some(ExportRange::Week),
            "month" => Some(ExportRange::Month),
            "lastMonth" => Some(ExportRange::LastMonth),
            "all" => Some(ExportRange::All),
            _ => None,
        }
    }

    /// The name the export file uses.
    pub fn label(self) -> &'static str {
        match self {
            ExportRange::Today => "Today",
            ExportRange::Week => "This week",
            ExportRange::Month => "This month",
            ExportRange::LastMonth => "Last month",
            ExportRange::All => "All",
        }
    }
}

/// How the rows are grouped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportGrouping {
    DayProjectAgent,
    Day,
    Project,
    Session,
}

impl ExportGrouping {
    /// The grouping named by its id (`dayProjectAgent`, `day`, `project`, `session`).
    pub fn parse(name: &str) -> Option<ExportGrouping> {
        match name {
            "dayProjectAgent" => Some(ExportGrouping::DayProjectAgent),
            "day" => Some(ExportGrouping::Day),
            "project" => Some(ExportGrouping::Project),
            "session" => Some(ExportGrouping::Session),
            _ => None,
        }
    }
}

/// The first and last local day a range covers as `YYYY-MM-DD`; None means no limit on that side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayWindow {
    pub from: Option<String>,
    pub to: Option<String>,
}

/// The days a range covers, as seen at `now`. A week starts on Monday.
pub fn export_window(range: ExportRange, now: i64) -> DayWindow {
    let today = local_at(now).date_naive();
    let first_of_month = today.with_day(1).unwrap_or(today);
    let (from, to) = match range {
        ExportRange::Today => (Some(today), Some(today)),
        ExportRange::Week => (
            today.checked_sub_days(Days::new(u64::from(today.weekday().num_days_from_monday()))),
            Some(today),
        ),
        ExportRange::Month => (Some(first_of_month), Some(today)),
        ExportRange::LastMonth => {
            let previous = first_of_month.checked_sub_months(Months::new(1));
            (previous, first_of_month.checked_sub_days(Days::new(1)))
        }
        ExportRange::All => {
            return DayWindow {
                from: None,
                to: None,
            }
        }
    };
    DayWindow {
        from: from.map(date_key),
        to: to.map(date_key),
    }
}

fn in_window(window: &DayWindow, day: &str) -> bool {
    window.from.as_deref().is_none_or(|from| day >= from)
        && window.to.as_deref().is_none_or(|to| day <= to)
}

/// One CSV field. A text that a spreadsheet could run as a formula gets a quote mark first, and text with commas, quotes or line breaks is quoted.
pub fn csv_cell(value: &str) -> String {
    let safe = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if safe.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// A number as a CSV field; a value that is not finite is left empty.
pub fn csv_number(value: f64) -> String {
    if value.is_finite() {
        format!("{value}")
    } else {
        String::new()
    }
}

fn csv_line(cells: &[String]) -> String {
    cells.join(",")
}

/// The header row of the export.
pub const CSV_HEADER: [&str; 9] = [
    "date",
    "project",
    "agent",
    "model",
    "input",
    "output",
    "cache read",
    "cache write",
    "cost",
];

/// A session in the export: its key (its id, else its file name) and its detail.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportSession {
    pub key: String,
    pub detail: SessionDetail,
}

/// A cost a Claude session reported, counted on the day of its last report.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportCost {
    pub day: String,
    pub session_key: String,
    pub cwd: Option<String>,
    pub usd: f64,
}

/// Everything the export is built from.
pub struct CsvInput<'a> {
    pub now: i64,
    pub range: ExportRange,
    pub grouping: ExportGrouping,
    pub projects: &'a [Project],
    pub sessions: &'a [ExportSession],
    pub costs: &'a [ExportCost],
}

#[derive(Debug, Clone, Default)]
struct Group {
    day: String,
    project: String,
    agent: Option<Agent>,
    models: BTreeSet<String>,
    input: f64,
    output: f64,
    cache_read: f64,
    cache_write: f64,
    cost: Option<f64>,
}

fn group_key(
    grouping: ExportGrouping,
    day: &str,
    project: &str,
    agent: Agent,
    session: &str,
) -> String {
    match grouping {
        ExportGrouping::Day => day.to_string(),
        ExportGrouping::Project => project.to_string(),
        ExportGrouping::Session => session.to_string(),
        ExportGrouping::DayProjectAgent => [day, project, agent.id()].join("\0"),
    }
}

/// The day, project and agent a group shows; a column that the grouping does not split stays empty.
fn shown(grouping: ExportGrouping, group: &Group) -> [String; 3] {
    let agent = group.agent.map_or("", Agent::label).to_string();
    match grouping {
        ExportGrouping::Day => [group.day.clone(), String::new(), String::new()],
        ExportGrouping::Project => [String::new(), group.project.clone(), String::new()],
        _ => [group.day.clone(), group.project.clone(), agent],
    }
}

fn touch<'a>(
    groups: &'a mut BTreeMap<String, Group>,
    key: String,
    day: &str,
    project: &str,
    agent: Agent,
) -> &'a mut Group {
    let group = groups.entry(key).or_insert_with(|| Group {
        day: day.to_string(),
        project: project.to_string(),
        agent: Some(agent),
        ..Group::default()
    });
    if day < group.day.as_str() {
        group.day = day.to_string();
    }
    group
}

/// Case-blind order first, so names sort the way people expect, then exact order.
fn text_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

fn project_name(cwd: Option<&str>, projects: &[Project]) -> String {
    project_key_for(cwd, projects)
        .and_then(|id| projects.iter().find(|project| project.id == id))
        .map_or_else(|| "Other".to_string(), |project| project.name.clone())
}

/// The usage as CSV text: a header row and one row per group, oldest first, with CRLF line ends.
pub fn build_usage_csv(input: &CsvInput) -> String {
    let window = export_window(input.range, input.now);
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for session in input.sessions {
        let project = project_name(session.detail.cwd.as_deref(), input.projects);
        for row in &session.detail.rows {
            if !in_window(&window, &row.day) {
                continue;
            }
            let key = group_key(
                input.grouping,
                &row.day,
                &project,
                session.detail.agent,
                &session.key,
            );
            let group = touch(&mut groups, key, &row.day, &project, session.detail.agent);
            if !row.model.is_empty() {
                group.models.insert(row.model.clone());
            }
            group.input += row.input;
            group.output += row.output;
            group.cache_read += row.cache_read;
            group.cache_write += row.cache_write;
        }
    }
    for cost in input.costs {
        if !in_window(&window, &cost.day) {
            continue;
        }
        let project = project_name(cost.cwd.as_deref(), input.projects);
        let key = group_key(
            input.grouping,
            &cost.day,
            &project,
            Agent::Claude,
            &cost.session_key,
        );
        let group = touch(&mut groups, key, &cost.day, &project, Agent::Claude);
        group.cost = Some(group.cost.unwrap_or(0.0) + cost.usd);
    }
    let mut rows: Vec<(String, String, String, &Group)> = groups
        .values()
        .map(|group| {
            let [day, project, agent] = shown(input.grouping, group);
            (day, project, agent, group)
        })
        .collect();
    rows.sort_by(|a, b| {
        text_order(&a.0, &b.0)
            .then_with(|| text_order(&a.1, &b.1))
            .then_with(|| text_order(&a.2, &b.2))
    });
    let mut lines = vec![csv_line(
        &CSV_HEADER
            .iter()
            .map(|cell| csv_cell(cell))
            .collect::<Vec<_>>(),
    )];
    lines.extend(
        rows.iter()
            .map(|(day, project, agent, group)| row_line(day, project, agent, group)),
    );
    lines.join("\r\n") + "\r\n"
}

fn row_line(day: &str, project: &str, agent: &str, group: &Group) -> String {
    let models = group.models.iter().cloned().collect::<Vec<_>>().join("; ");
    let cost = group
        .cost
        .map(|usd| format!("{:.4}", usd).parse::<f64>().unwrap_or(usd))
        .map(csv_number)
        .unwrap_or_default();
    csv_line(&[
        csv_cell(day),
        csv_cell(project),
        csv_cell(agent),
        csv_cell(&models),
        csv_number(group.input),
        csv_number(group.output),
        csv_number(group.cache_read),
        csv_number(group.cache_write),
        cost,
    ])
}

/// The export file name, such as `dawsha-usage-last-month-2026-11-11.csv`.
pub fn export_file_name(range: ExportRange, now: i64) -> String {
    let label = range
        .label()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    format!("dawsha-usage-{label}-{}.csv", day_key(now))
}
