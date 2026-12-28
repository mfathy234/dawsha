//! The usage report: tokens and cost per bucket, agent and project, and the 5 hour and weekly limit readings in a range.
use crate::agent::{project_key_for, Agent, PerAgent, Project};
use crate::history::{LimitReading, UsageHistory};
use crate::parse::UsageFile;
use crate::time::{day_key, hour_key, hour_start};
use crate::window::{range_window, RangeWindow, UsageRange};
use std::collections::BTreeMap;

/// How a session folder was found, and how many of its session files fall in the range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageSource {
    pub agent: Agent,
    pub found: bool,
    pub files: usize,
}

/// Tokens and reported cost for one agent in one bucket; cost is None when the agent reports none.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AgentAmount {
    pub tokens: f64,
    pub cost_usd: Option<f64>,
}

/// One hour or one day of the range.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageBucket {
    pub key: String,
    pub per_agent: PerAgent<AgentAmount>,
}

/// Usage of one project, or of the sessions outside every project (`project_id` None).
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectUsage {
    pub project: String,
    pub project_id: Option<String>,
    pub sessions: usize,
    pub tokens: f64,
    pub cost_usd: Option<f64>,
    pub top_agent: Option<Agent>,
}

/// Usage of one agent over the whole range.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentUsage {
    pub agent: Agent,
    pub sessions: usize,
    pub tokens: f64,
    pub cache_read: f64,
    pub cost_usd: Option<f64>,
}

/// One limit reading: the percent used at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimitPoint {
    pub at: i64,
    pub percent: f64,
}

/// The readings of one limit window, oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitSeries {
    pub key: String,
    pub label: &'static str,
    pub points: Vec<LimitPoint>,
}

/// The whole report for one range.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageReport {
    pub range: UsageRange,
    pub generated_at: i64,
    pub start: i64,
    pub end: i64,
    pub hourly: bool,
    pub buckets: Vec<UsageBucket>,
    pub by_project: Vec<ProjectUsage>,
    pub by_agent: Vec<AgentUsage>,
    pub limits: Vec<LimitSeries>,
    pub has_cost: bool,
    pub has_tokens: bool,
    pub sources: Vec<UsageSource>,
}

/// What the report is built from.
pub struct ReportInput<'a> {
    pub range: UsageRange,
    pub now: i64,
    pub files: &'a [UsageFile],
    pub projects: &'a [Project],
    pub history: &'a UsageHistory,
    pub sources: Vec<UsageSource>,
}

#[derive(Debug, Default)]
struct ProjectTally {
    sessions: usize,
    tokens: f64,
    cost_usd: Option<f64>,
    per_agent: PerAgent<f64>,
}

const OTHER: &str = "Other";

fn in_window(window: &RangeWindow, at: i64) -> bool {
    at >= window.start && at <= window.end
}

fn add_cost(current: Option<f64>, usd: f64) -> Option<f64> {
    Some(current.unwrap_or(0.0) + usd)
}

/// Builds the report for the range. Hours of files outside the range are left out, and a file that had any use counts as a session.
pub fn build_usage_report(input: &ReportInput) -> UsageReport {
    let window = range_window(input.range, input.now);
    let mut buckets: BTreeMap<String, UsageBucket> = window
        .keys
        .iter()
        .map(|key| {
            (
                key.clone(),
                UsageBucket {
                    key: key.clone(),
                    per_agent: PerAgent::default(),
                },
            )
        })
        .collect();
    let mut agents: PerAgent<AgentUsage> = PerAgent {
        claude: AgentUsage {
            agent: Agent::Claude,
            sessions: 0,
            tokens: 0.0,
            cache_read: 0.0,
            cost_usd: None,
        },
        codex: AgentUsage {
            agent: Agent::Codex,
            sessions: 0,
            tokens: 0.0,
            cache_read: 0.0,
            cost_usd: None,
        },
        agy: AgentUsage {
            agent: Agent::Agy,
            sessions: 0,
            tokens: 0.0,
            cache_read: 0.0,
            cost_usd: None,
        },
    };
    let mut projects: BTreeMap<Option<String>, ProjectTally> = BTreeMap::new();
    let has_tokens = tally_tokens(input, &window, &mut buckets, &mut agents, &mut projects);
    let has_cost = tally_costs(input, &window, &mut buckets, &mut agents, &mut projects);
    let names: BTreeMap<&str, &str> = input
        .projects
        .iter()
        .map(|project| (project.id.as_str(), project.name.as_str()))
        .collect();
    let mut by_project: Vec<ProjectUsage> = projects
        .into_iter()
        .map(|(key, value)| project_usage(key, value, &names))
        .collect();
    by_project.sort_by(|a, b| {
        b.tokens
            .total_cmp(&a.tokens)
            .then_with(|| a.project.cmp(&b.project))
    });
    UsageReport {
        range: input.range,
        generated_at: input.now,
        start: window.start,
        end: window.end,
        hourly: window.hourly,
        buckets: window
            .keys
            .iter()
            .filter_map(|key| buckets.remove(key))
            .collect(),
        by_project,
        by_agent: Agent::ALL
            .iter()
            .map(|agent| agents.get(*agent).clone())
            .collect(),
        limits: limit_series(&input.history.limits, &window),
        has_cost,
        has_tokens,
        sources: input.sources.clone(),
    }
}

fn project_usage(
    key: Option<String>,
    value: ProjectTally,
    names: &BTreeMap<&str, &str>,
) -> ProjectUsage {
    let top_agent = Agent::ALL
        .iter()
        .copied()
        .fold(None, |best: Option<Agent>, agent| {
            let amount = *value.per_agent.get(agent);
            match best {
                _ if amount <= 0.0 => best,
                None => Some(agent),
                Some(current) if amount > *value.per_agent.get(current) => Some(agent),
                Some(_) => best,
            }
        });
    let name = key
        .as_deref()
        .and_then(|id| names.get(id))
        .map_or(OTHER, |name| *name);
    ProjectUsage {
        project: name.to_string(),
        project_id: key,
        sessions: value.sessions,
        tokens: value.tokens,
        cost_usd: value.cost_usd,
        top_agent,
    }
}

fn tally_tokens(
    input: &ReportInput,
    window: &RangeWindow,
    buckets: &mut BTreeMap<String, UsageBucket>,
    agents: &mut PerAgent<AgentUsage>,
    projects: &mut BTreeMap<Option<String>, ProjectTally>,
) -> bool {
    let mut has_tokens = false;
    for file in input.files {
        let project = project_key_for(file.cwd.as_deref(), input.projects);
        let mut used = 0.0;
        for (hour, usage) in &file.hours {
            let Some(start) = hour_start(hour) else {
                continue;
            };
            if !in_window(window, start) {
                continue;
            }
            let key = if window.hourly {
                hour.clone()
            } else {
                hour.chars().take(10).collect()
            };
            let Some(bucket) = buckets.get_mut(&key) else {
                continue;
            };
            bucket.per_agent.get_mut(file.agent).tokens += usage.tokens;
            let agent = agents.get_mut(file.agent);
            agent.tokens += usage.tokens;
            agent.cache_read += usage.cache_read;
            let tally = projects.entry(project.clone()).or_default();
            tally.tokens += usage.tokens;
            *tally.per_agent.get_mut(file.agent) += usage.tokens;
            used += usage.tokens + usage.cache_read;
        }
        has_tokens |= used > 0.0;
        // A helper is part of its session, not one more.
        if used > 0.0 && !file.helper {
            agents.get_mut(file.agent).sessions += 1;
            projects.entry(project).or_default().sessions += 1;
        }
    }
    has_tokens
}

fn tally_costs(
    input: &ReportInput,
    window: &RangeWindow,
    buckets: &mut BTreeMap<String, UsageBucket>,
    agents: &mut PerAgent<AgentUsage>,
    projects: &mut BTreeMap<Option<String>, ProjectTally>,
) -> bool {
    let mut has_cost = false;
    for cost in input.history.costs.values() {
        if !in_window(window, cost.at) {
            continue;
        }
        let key = if window.hourly {
            hour_key(cost.at)
        } else {
            day_key(cost.at)
        };
        let Some(bucket) = buckets.get_mut(&key) else {
            continue;
        };
        has_cost = true;
        let claude = &mut bucket.per_agent.claude;
        claude.cost_usd = add_cost(claude.cost_usd, cost.usd);
        let agent = agents.get_mut(Agent::Claude);
        agent.cost_usd = add_cost(agent.cost_usd, cost.usd);
        let tally = projects
            .entry(project_key_for(cost.cwd.as_deref(), input.projects))
            .or_default();
        tally.cost_usd = add_cost(tally.cost_usd, cost.usd);
    }
    has_cost
}

const LIMIT_ORDER: [(&str, &str); 2] = [("five_hour", "5h limit"), ("seven_day", "Weekly limit")];

fn limit_series(readings: &[LimitReading], window: &RangeWindow) -> Vec<LimitSeries> {
    let mut sorted: Vec<&LimitReading> = readings.iter().collect();
    sorted.sort_by_key(|reading| reading.at);
    LIMIT_ORDER
        .iter()
        .filter_map(|(key, label)| {
            let points: Vec<LimitPoint> = sorted
                .iter()
                .filter(|reading| in_window(window, reading.at))
                .filter_map(|reading| {
                    reading.windows.get(*key).map(|percent| LimitPoint {
                        at: reading.at,
                        percent: *percent,
                    })
                })
                .collect();
            (!points.is_empty()).then(|| LimitSeries {
                key: (*key).to_string(),
                label,
                points,
            })
        })
        .collect()
}
