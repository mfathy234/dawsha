//! The snapshot the app shows for today: tokens and cost per session and per project, from the hours and costs read so far.
use crate::agent::{project_key_for, PerAgent, Project};
use crate::history::UsageHistory;
use crate::parse::UsageFile;
use crate::time::day_key;
use std::collections::BTreeMap;

/// Tokens and reported cost; cost is None when none was reported.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Totals {
    pub tokens: f64,
    pub cost_usd: Option<f64>,
}

/// One project's usage today, in total and per agent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectToday {
    pub tokens: f64,
    pub cost_usd: Option<f64>,
    pub per_agent: PerAgent<Totals>,
}

/// What the app shows right now: sessions by id, projects with usage today, and the spend in each limited project's window.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageSnapshot {
    pub generated_at: i64,
    pub sessions: BTreeMap<String, Totals>,
    pub projects_today: BTreeMap<String, ProjectToday>,
    pub spend: BTreeMap<String, f64>,
}

/// Builds the snapshot as of `now`. Spend is filled in by the caller, which knows the spending limits.
pub fn build_usage_snapshot(
    now: i64,
    files: &[UsageFile],
    projects: &[Project],
    history: &UsageHistory,
) -> UsageSnapshot {
    let today = day_key(now);
    let mut sessions: BTreeMap<String, Totals> = BTreeMap::new();
    let mut projects_today: BTreeMap<String, ProjectToday> = BTreeMap::new();
    for file in files {
        let project = project_key_for(file.cwd.as_deref(), projects);
        let total: f64 = file.hours.values().map(|usage| usage.tokens).sum();
        let today_tokens: f64 = file
            .hours
            .iter()
            .filter(|(hour, _)| hour.starts_with(&today))
            .map(|(_, usage)| usage.tokens)
            .sum();
        if let Some(session) = file.session_id.as_deref().filter(|_| total > 0.0) {
            let known = sessions.get(session).map_or(0.0, |totals| totals.tokens);
            sessions.insert(
                session.to_string(),
                Totals {
                    tokens: known + total,
                    cost_usd: None,
                },
            );
        }
        if let Some(id) = project.filter(|_| today_tokens > 0.0) {
            let entry = projects_today.entry(id).or_default();
            entry.tokens += today_tokens;
            entry.per_agent.get_mut(file.agent).tokens += today_tokens;
        }
    }
    for (session, cost) in &history.costs {
        let known = sessions.get(session).map_or(0.0, |totals| totals.tokens);
        sessions.insert(
            session.clone(),
            Totals {
                tokens: known,
                cost_usd: Some(cost.usd),
            },
        );
        if day_key(cost.at) != today {
            continue;
        }
        let Some(id) = project_key_for(cost.cwd.as_deref(), projects) else {
            continue;
        };
        let entry = projects_today.entry(id).or_default();
        entry.cost_usd = Some(entry.cost_usd.unwrap_or(0.0) + cost.usd);
        let claude = &mut entry.per_agent.claude;
        claude.cost_usd = Some(claude.cost_usd.unwrap_or(0.0) + cost.usd);
    }
    projects_today.retain(|_, value| value.tokens > 0.0 || value.cost_usd.unwrap_or(0.0) > 0.0);
    UsageSnapshot {
        generated_at: now,
        sessions,
        projects_today,
        spend: BTreeMap::new(),
    }
}
