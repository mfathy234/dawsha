//! The Usage page's view-model: the report it shows, the tiles, the sorting and the pace of a limit.

use crate::cost_page::{self, CostData};
use crate::format::{format_tokens, format_usd, NOT_REPORTED};
use dawsha_usage::agent::{Agent, Project};
use dawsha_usage::ledger::{price_report, range_cost};
use dawsha_usage::report::{AgentUsage, LimitPoint, ProjectUsage, UsageBucket, UsageReport};
use dawsha_usage::scan::Homes;
use dawsha_usage::service::UsageService;
use dawsha_usage::window::{range_window, UsageRange};
use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const LOOKBACK_MS: i64 = 90 * 60_000;
const MIN_SPAN_MS: i64 = 5 * 60_000;
const MIN_RISE: f64 = 1.0;
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// The service the page reads with, kept so unchanged session files are not parsed again.
pub type SharedService = Arc<Mutex<UsageService>>;

/// A report and, for the 7 day range, the longer one its change is worked out from.
#[derive(Debug, Clone)]
pub struct Reports {
    pub shown: UsageReport,
    pub longer: Option<UsageReport>,
    /// The same range at API prices.
    pub cost: Arc<CostData>,
}

/// Reads the report for `range` from the agents' folders.
pub fn load(
    service: &SharedService,
    homes: &Homes,
    range: UsageRange,
    now: i64,
    projects: &[Project],
) -> Result<Reports, String> {
    let mut service = service
        .lock()
        .map_err(|_| "Could not read the usage history.".to_string())?;
    service.load();
    let (mut shown, files) = service.report_with_files(homes, range, now, projects);
    let window = range_window(range, now);
    let priced = range_cost(&files, projects, &window);
    price_report(&mut shown, &priced);
    let longer = (range == UsageRange::Days7)
        .then(|| service.report(homes, UsageRange::Days30, now, projects));
    drop(service);
    let (sessions, more) =
        cost_page::session_rows(homes, &files, projects, window.start, window.end);
    let cost = Arc::new(CostData {
        range: priced,
        sessions,
        more,
    });
    Ok(Reports {
        shown,
        longer,
        cost,
    })
}

/// A new service over the history file.
pub fn service(history: PathBuf) -> SharedService {
    Arc::new(Mutex::new(UsageService::new(history)))
}

/// What the chart draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Metric {
    #[default]
    Tokens,
    Cost,
}

/// A column of a table that rows can be ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Name,
    Sessions,
    Tokens,
    CacheRead,
    Cost,
    TopAgent,
}

/// The ordering of one table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort {
    pub column: Column,
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            column: Column::Tokens,
            descending: true,
        }
    }
}

impl Sort {
    /// The ordering after `column`'s head was pressed: the other direction, or that column, text from A.
    pub fn next(self, column: Column) -> Sort {
        if self.column == column {
            return Sort {
                column,
                descending: !self.descending,
            };
        }
        Sort {
            column,
            descending: !matches!(column, Column::Name | Column::TopAgent),
        }
    }
}

#[derive(PartialEq, PartialOrd)]
enum Value {
    Number(f64),
    Text(String),
}

fn ordered(left: Option<Value>, right: Option<Value>, descending: bool) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => {
            let order = left.partial_cmp(&right).unwrap_or(Ordering::Equal);
            if descending {
                order.reverse()
            } else {
                order
            }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// The project rows in the table's order; rows with nothing to compare stay last.
pub fn sorted_projects(rows: &[ProjectUsage], sort: Sort) -> Vec<&ProjectUsage> {
    let value = |row: &ProjectUsage| match sort.column {
        Column::Name => Some(Value::Text(row.project.to_lowercase())),
        Column::Sessions => Some(Value::Number(row.sessions as f64)),
        Column::Tokens | Column::CacheRead => Some(Value::Number(row.tokens)),
        Column::Cost => row.cost_usd.map(Value::Number),
        Column::TopAgent => row
            .top_agent
            .map(|agent| Value::Text(agent_name(agent).to_string())),
    };
    let mut sorted: Vec<&ProjectUsage> = rows.iter().collect();
    sorted.sort_by(|a, b| ordered(value(a), value(b), sort.descending));
    sorted
}

/// The agent rows of the shown agents in the table's order.
pub fn sorted_agents<'a>(
    rows: &'a [AgentUsage],
    shown: &[Agent],
    sort: Sort,
) -> Vec<&'a AgentUsage> {
    let value = |row: &AgentUsage| match sort.column {
        Column::Name | Column::TopAgent => Some(Value::Text(agent_name(row.agent).to_string())),
        Column::Sessions => Some(Value::Number(row.sessions as f64)),
        Column::Tokens => Some(Value::Number(row.tokens)),
        Column::CacheRead => Some(Value::Number(row.cache_read)),
        Column::Cost => row.cost_usd.map(Value::Number),
    };
    let mut sorted: Vec<&AgentUsage> = rows.iter().filter(|r| shown.contains(&r.agent)).collect();
    sorted.sort_by(|a, b| ordered(value(a), value(b), sort.descending));
    sorted
}

/// The agent's full name.
pub fn agent_name(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude Code",
        Agent::Codex => "Codex",
        Agent::Agy => "Antigravity",
    }
}

/// The agents with a session folder or any use in the range.
pub fn shown_agents(report: &UsageReport) -> Vec<Agent> {
    Agent::ALL
        .into_iter()
        .filter(|agent| {
            report.sources.iter().any(|s| s.agent == *agent && s.found)
                || report.by_agent.iter().any(|row| {
                    row.agent == *agent
                        && (row.sessions > 0
                            || row.tokens > 0.0
                            || row.cost_usd.unwrap_or(0.0) > 0.0)
                })
        })
        .collect()
}

fn bucket_tokens(bucket: &UsageBucket) -> f64 {
    Agent::ALL
        .into_iter()
        .map(|agent| bucket.per_agent.get(agent).tokens)
        .sum()
}

fn bucket_cost(bucket: &UsageBucket) -> Option<f64> {
    Agent::ALL
        .into_iter()
        .filter_map(|agent| bucket.per_agent.get(agent).cost_usd)
        .fold(None, |total, cost| Some(total.unwrap_or(0.0) + cost))
}

fn cost_of(buckets: &[UsageBucket]) -> Option<f64> {
    buckets
        .iter()
        .filter_map(bucket_cost)
        .fold(None, |total, cost| Some(total.unwrap_or(0.0) + cost))
}

fn change(current: Option<f64>, previous: Option<f64>) -> Option<String> {
    let (current, previous) = (current?, previous.filter(|p| *p > 0.0)?);
    let percent = ((current - previous) / previous * 100.0).round();
    Some(if percent == 0.0 {
        "Same as the previous 7 days".to_string()
    } else {
        let way = if percent > 0.0 { "Up" } else { "Down" };
        format!("{way} {:.0}% vs the previous 7 days", percent.abs())
    })
}

/// One tile: its word, the big value and the line under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    pub label: &'static str,
    pub value: String,
    pub note: Option<String>,
}

/// The four tiles of a report.
pub fn tiles(reports: &Reports) -> [Tile; 4] {
    let report = &reports.shown;
    let cost = cost_of(&report.buckets);
    let tokens = report
        .by_agent
        .iter()
        .map(|row| row.tokens)
        .fold(0.0, |a, b| a + b);
    let cache = report
        .by_agent
        .iter()
        .map(|row| row.cache_read)
        .fold(0.0, |a, b| a + b);
    let previous = reports.longer.as_ref().and_then(|longer| {
        let count = longer.buckets.len();
        (count >= 14).then(|| &longer.buckets[count - 14..count - 7])
    });
    let token_change = previous
        .and_then(|buckets| change(Some(tokens), Some(buckets.iter().map(bucket_tokens).sum())));
    let cache_note = format!("{} cache reads", format_tokens(cache));
    let sessions: usize = report.by_agent.iter().map(|row| row.sessions).sum();
    let by_agent: Vec<String> = report
        .by_agent
        .iter()
        .filter(|row| row.sessions > 0)
        .map(|row| format!("{} {}", row.sessions, row.agent.label()))
        .collect();
    let busiest = report
        .buckets
        .iter()
        .map(|bucket| (bucket, bucket_tokens(bucket)))
        .filter(|(_, tokens)| *tokens > 0.0)
        .fold(None::<(&UsageBucket, f64)>, |best, next| match best {
            Some(best) if best.1 >= next.1 => Some(best),
            _ => Some(next),
        });
    [
        Tile {
            label: "Spend",
            value: cost.map_or_else(|| NOT_REPORTED.to_string(), format_usd),
            note: change(cost, previous.and_then(cost_of)),
        },
        Tile {
            label: "Tokens",
            value: format_tokens(tokens),
            note: Some(match token_change {
                Some(change) => format!("{change} · {cache_note}"),
                None => cache_note,
            }),
        },
        Tile {
            label: "Sessions",
            value: sessions.to_string(),
            note: (!by_agent.is_empty()).then(|| by_agent.join(", ")),
        },
        Tile {
            label: if report.hourly {
                "Busiest hour"
            } else {
                "Busiest day"
            },
            value: busiest.map_or_else(
                || NOT_REPORTED.to_string(),
                |(bucket, _)| busiest_name(&bucket.key, report.hourly),
            ),
            note: busiest.map(|(_, tokens)| format!("{} tokens", format_tokens(tokens))),
        },
    ]
}

/// The short weekday of a `YYYY-MM-DD` key and its day of the month.
fn weekday(key: &str) -> Option<(&'static str, u32)> {
    use chrono::Datelike;
    let date = dawsha_usage::time::key_date(key)?;
    let name = WEEKDAYS.get(date.weekday().num_days_from_sunday() as usize)?;
    Some((name, date.day()))
}

fn busiest_name(key: &str, hourly: bool) -> String {
    if hourly {
        return format!("{}:00", key.get(11..).unwrap_or_default());
    }
    weekday(key).map_or_else(|| key.to_string(), |(name, day)| format!("{name} {day}"))
}

/// One column of the chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    /// The word under the column; empty where the axis leaves it out.
    pub label: String,
    /// The column's value per shown agent.
    pub parts: Vec<(Agent, f64)>,
    /// What the pointer over the column says.
    pub tip: String,
}

/// The chart's columns for `metric`.
pub fn bars(report: &UsageReport, shown: &[Agent], metric: Metric) -> Vec<Bar> {
    let count = report.buckets.len();
    report
        .buckets
        .iter()
        .enumerate()
        .map(|(index, bucket)| {
            let parts: Vec<(Agent, f64)> = shown
                .iter()
                .map(|agent| {
                    let amount = bucket.per_agent.get(*agent);
                    let value = match metric {
                        Metric::Tokens => amount.tokens,
                        Metric::Cost => amount.cost_usd.unwrap_or(0.0),
                    };
                    (*agent, value)
                })
                .collect();
            let words: Vec<String> = parts
                .iter()
                .filter(|(_, value)| *value > 0.0)
                .map(|(agent, value)| {
                    format!("{} {}", agent_name(*agent), amount_text(*value, metric))
                })
                .collect();
            let when = busiest_name(&bucket.key, report.hourly);
            let used = if words.is_empty() {
                "no use".to_string()
            } else {
                words.join(", ")
            };
            let label = if report.hourly {
                if index % 3 == 0 {
                    bucket.key.get(11..).unwrap_or_default().to_string()
                } else {
                    String::new()
                }
            } else {
                match weekday(&bucket.key) {
                    Some((name, _)) if count <= 7 => name.to_string(),
                    Some((_, day)) if index % 5 == 0 || index + 1 == count => day.to_string(),
                    _ => String::new(),
                }
            };
            Bar {
                label,
                parts,
                tip: format!("{when}: {used}"),
            }
        })
        .collect()
}

/// A chart value: tokens short, cost in dollars.
pub fn amount_text(value: f64, metric: Metric) -> String {
    match metric {
        Metric::Tokens => format_tokens(value),
        Metric::Cost => format_usd(value),
    }
}

/// The sentences under the tables: what the dash means and what is not counted.
pub fn notes(report: &UsageReport, shown: &[Agent]) -> String {
    let mut lines = vec![format!("{NOT_REPORTED} means not reported.")];
    for source in &report.sources {
        if !source.found && shown.contains(&source.agent) {
            lines.push(format!(
                "No {} history found, so it is not counted.",
                agent_name(source.agent)
            ));
        }
    }
    lines.push(format!(
        "Cost is what the API would charge, not a bill. Prices checked {}. Tokens in the chart and tables leave out cache reads.",
        dawsha_usage::price::CHECKED
    ));
    lines.push("Read from your agents' folders. Nothing leaves this computer.".to_string());
    lines.join(" ")
}

fn duration(minutes: i64) -> String {
    if minutes < 60 {
        return format!("{minutes}m");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return match minutes % 60 {
            0 => format!("{hours}h"),
            rest => format!("{hours}h {rest}m"),
        };
    }
    match hours % 24 {
        0 => format!("{}d", hours / 24),
        rest => format!("{}d {rest}h", hours / 24),
    }
}

/// When a window resets, in days once it is more than one away.
pub fn resets(resets_at: Option<i64>, now: i64) -> String {
    match resets_at {
        None => "Reset time not reported".to_string(),
        Some(at) if at <= now => "Resets now".to_string(),
        Some(at) => format!(
            "Resets in {}",
            duration(((at - now + 30_000) / 60_000).max(1))
        ),
    }
}

/// How the current use of a window is heading, from its readings; None when there are too few to say.
pub fn pace(points: &[LimitPoint], resets_at: Option<i64>, now: i64) -> Option<String> {
    let mut sorted = points.to_vec();
    sorted.sort_by_key(|point| point.at);
    let start = (1..sorted.len())
        .rfind(|&i| sorted[i].percent < sorted[i - 1].percent - 0.5)
        .unwrap_or(0);
    let cycle: Vec<&LimitPoint> = sorted[start..]
        .iter()
        .filter(|point| point.at >= now - LOOKBACK_MS && point.at <= now)
        .collect();
    let (first, last) = (cycle.first()?, cycle.last()?);
    let span = last.at - first.at;
    if cycle.len() < 2 || span < MIN_SPAN_MS {
        return None;
    }
    if last.percent >= 100.0 {
        return Some("Limit reached".to_string());
    }
    let on_track = Some("On track".to_string());
    let rise = last.percent - first.percent;
    if rise < MIN_RISE {
        return on_track;
    }
    let left = ((100.0 - last.percent) / rise * span as f64 - (now - last.at) as f64).max(0.0);
    if resets_at.is_some_and(|at| now as f64 + left >= at as f64) {
        return on_track;
    }
    Some(format!(
        "At this pace you reach 100% in about {}",
        duration(((left / 60_000.0).round() as i64).max(1))
    ))
}
