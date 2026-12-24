//! What the Usage tab shows, built from the usage reports for today and for the last 7 days: the totals, the agents and
//! projects behind them, and the notes, worded as the Dawsha 1 Usage panel words them.

use crate::format::{cost_text, format_tokens, NOT_REPORTED};
use chrono::Datelike;
use dawsha_usage::agent::Agent;
use dawsha_usage::report::{UsageBucket, UsageReport};
use dawsha_usage::time::key_date;

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const NO_USAGE: &str = "No usage found in this range.";
const NO_PROJECTS: &str = "No projects used in this range.";

/// The Usage tab's content for both ranges.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageView {
    /// Totals for today.
    pub today: Summary,
    /// Totals for the last 7 days.
    pub week: Summary,
    /// Totals for the last 30 days.
    pub month: Summary,
    /// Notes under the tables, such as which agents report no cost.
    pub notes: Vec<String>,
}

/// One range's totals and tables.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Summary {
    /// The summary tiles: spend, tokens, sessions and the busiest hour or day.
    pub tiles: Vec<Tile>,
    /// The sentence shown instead of the tables, when there is no usage.
    pub empty: Option<String>,
    /// One line per agent that ran in the range, most tokens first.
    pub agents: Vec<AgentLine>,
    /// One line per project used in the range, most tokens first.
    pub projects: Vec<ProjectLine>,
    /// The sentence shown instead of the project list, when no project was used.
    pub no_projects: Option<String>,
}

/// A summary tile: a label, a value and an optional note.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// The tile's heading.
    pub label: String,
    /// The value, formatted.
    pub value: String,
    /// A small note under the value.
    pub note: Option<String>,
}

/// One agent's row in the By agent table.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentLine {
    /// The agent's name, such as "Claude Code".
    pub name: String,
    /// Sessions in the range.
    pub sessions: usize,
    /// Tokens, formatted.
    pub tokens: String,
    /// Cache-read tokens, formatted.
    pub cache_read: String,
    /// Cost, or the dash when none was reported.
    pub cost: String,
}

/// One project's row in the By project list.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectLine {
    /// The project's name.
    pub name: String,
    /// Sessions in the range.
    pub sessions: usize,
    /// Tokens, formatted.
    pub tokens: String,
    /// Cost, or the dash when none was reported.
    pub cost: String,
    /// The agent that used the most of it, when known.
    pub top_agent: Option<&'static str>,
    /// The project's tokens as a share of the largest project's, 0 to 1, for its bar.
    pub share: f64,
}

impl UsageView {
    /// The view for the two reports.
    pub fn build(today: &UsageReport, week: &UsageReport) -> Self {
        Self::build_with_month(today, week, week)
    }

    /// The view for today and the last 7 and 30 days.
    pub fn build_with_month(today: &UsageReport, week: &UsageReport, month: &UsageReport) -> Self {
        Self {
            today: Summary::build(today),
            week: Summary::build(week),
            month: Summary::build(month),
            notes: notes(week),
        }
    }
}

impl Summary {
    fn build(report: &UsageReport) -> Self {
        let tokens: f64 = report.by_agent.iter().map(|row| row.tokens).sum();
        let cache: f64 = report.by_agent.iter().map(|row| row.cache_read).sum();
        let sessions: usize = report.by_agent.iter().map(|row| row.sessions).sum();
        Self {
            tiles: vec![
                Tile {
                    label: "Spend".into(),
                    value: cost_text(spend(report)),
                    note: None,
                },
                Tile {
                    label: "Tokens".into(),
                    value: format_tokens(tokens),
                    note: (cache > 0.0).then(|| format!("{} cache reads", format_tokens(cache))),
                },
                Tile {
                    label: "Sessions".into(),
                    value: sessions.to_string(),
                    note: session_note(report),
                },
                busiest_tile(report),
            ],
            empty: (!report.has_tokens).then(|| NO_USAGE.to_string()),
            agents: agent_lines(report),
            projects: project_lines(report),
            no_projects: report
                .by_project
                .is_empty()
                .then(|| NO_PROJECTS.to_string()),
        }
    }
}

fn spend(report: &UsageReport) -> Option<f64> {
    report
        .buckets
        .iter()
        .filter_map(bucket_cost)
        .reduce(|a, b| a + b)
}

fn bucket_cost(bucket: &UsageBucket) -> Option<f64> {
    Agent::ALL
        .iter()
        .filter_map(|agent| bucket.per_agent.get(*agent).cost_usd)
        .reduce(|a, b| a + b)
}

fn bucket_tokens(bucket: &UsageBucket) -> f64 {
    Agent::ALL
        .iter()
        .map(|agent| bucket.per_agent.get(*agent).tokens)
        .sum()
}

fn session_note(report: &UsageReport) -> Option<String> {
    let parts: Vec<String> = report
        .by_agent
        .iter()
        .filter(|row| row.sessions > 0)
        .map(|row| format!("{} {}", row.sessions, row.agent.label()))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn busiest_tile(report: &UsageReport) -> Tile {
    let label = if report.hourly {
        "Busiest hour"
    } else {
        "Busiest day"
    };
    let mut best: Option<(&UsageBucket, f64)> = None;
    for bucket in &report.buckets {
        let tokens = bucket_tokens(bucket);
        if tokens > 0.0 && best.is_none_or(|(_, top)| tokens > top) {
            best = Some((bucket, tokens));
        }
    }
    match best {
        Some((bucket, tokens)) => Tile {
            label: label.into(),
            value: bucket_label(&bucket.key, report.hourly),
            note: Some(format!("{} tokens", format_tokens(tokens))),
        },
        None => Tile {
            label: label.into(),
            value: NOT_REPORTED.into(),
            note: None,
        },
    }
}

fn bucket_label(key: &str, hourly: bool) -> String {
    if hourly {
        return format!("{}:00", key.get(11..).unwrap_or(key));
    }
    match key_date(key) {
        Some(date) => {
            let weekday = usize::try_from(date.weekday().num_days_from_sunday())
                .ok()
                .and_then(|index| WEEKDAYS.get(index))
                .copied()
                .unwrap_or("");
            format!("{weekday} {}", date.day())
        }
        None => key.to_string(),
    }
}

fn agent_lines(report: &UsageReport) -> Vec<AgentLine> {
    let mut rows: Vec<_> = report
        .by_agent
        .iter()
        .filter(|row| row.sessions > 0 || row.tokens > 0.0 || row.cost_usd.is_some_and(|c| c > 0.0))
        .collect();
    rows.sort_by(|a, b| b.tokens.total_cmp(&a.tokens));
    rows.into_iter()
        .map(|row| AgentLine {
            name: agent_name(row.agent).to_string(),
            sessions: row.sessions,
            tokens: format_tokens(row.tokens),
            cache_read: format_tokens(row.cache_read),
            cost: cost_text(row.cost_usd),
        })
        .collect()
}

fn project_lines(report: &UsageReport) -> Vec<ProjectLine> {
    let mut rows: Vec<_> = report.by_project.iter().collect();
    rows.sort_by(|a, b| b.tokens.total_cmp(&a.tokens));
    let top = rows.first().map_or(0.0, |row| row.tokens);
    rows.into_iter()
        .map(|row| ProjectLine {
            name: row.project.clone(),
            sessions: row.sessions,
            tokens: format_tokens(row.tokens),
            cost: cost_text(row.cost_usd),
            top_agent: row.top_agent.map(|agent| agent.label()),
            share: if top > 0.0 { row.tokens / top } else { 0.0 },
        })
        .collect()
}

fn notes(report: &UsageReport) -> Vec<String> {
    let mut notes = vec![format!("{NOT_REPORTED} means not reported.")];
    if report
        .sources
        .iter()
        .any(|source| source.found && source.agent != Agent::Claude)
    {
        notes.push("Codex reports tokens only, so it has no cost.".into());
    }
    if report.has_cost {
        notes.push(
            "Cost counts on the day of a session's last report. Tokens leave out cache reads."
                .into(),
        );
    } else {
        notes.push(
            "Cost appears for Claude Code sessions once Show live session info is on (Theme popover)."
                .into(),
        );
    }
    notes
}

fn agent_name(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude Code",
        Agent::Codex => "Codex",
        Agent::Agy => "Antigravity",
    }
}
