//! Spending limits per project: what has been spent in the current day or week, from the reported session costs.
use crate::agent::Project;
use crate::history::SessionCost;
use crate::time::{date_key, local_at, monday_of};
use std::collections::BTreeMap;

/// The length of a spending window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpendPeriod {
    Day,
    Week,
}

/// A dollar limit for one project over one period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpendLimit {
    pub amount_usd: f64,
    pub period: SpendPeriod,
}

/// The key of the window a timestamp falls in: the local day, or the Monday of its local week.
pub fn spend_period_key(at: i64, period: SpendPeriod) -> String {
    let date = local_at(at).date_naive();
    match period {
        SpendPeriod::Day => date_key(date),
        SpendPeriod::Week => date_key(monday_of(date)),
    }
}

fn normalized_folder(value: &str) -> String {
    let unified = value.replace('\\', "/");
    unified.strip_suffix('/').unwrap_or(&unified).to_lowercase()
}

fn project_for<'a>(cwd: &str, limited: &[(&'a Project, SpendLimit)]) -> Option<&'a Project> {
    let path = normalized_folder(cwd);
    let mut by_length: Vec<&(&Project, SpendLimit)> = limited.iter().collect();
    by_length.sort_by_key(|(project, _)| std::cmp::Reverse(project.folder.len()));
    by_length
        .into_iter()
        .map(|(project, _)| *project)
        .find(|project| {
            let root = normalized_folder(&project.folder);
            path == root || path.starts_with(&format!("{root}/"))
        })
}

/// What each limited project has spent in its current window. Costs reported after `now`, or in an earlier window, are left out.
pub fn spend_totals(
    projects: &[Project],
    limits: &BTreeMap<String, SpendLimit>,
    costs: &BTreeMap<String, SessionCost>,
    now: i64,
) -> BTreeMap<String, f64> {
    let limited: Vec<(&Project, SpendLimit)> = projects
        .iter()
        .filter_map(|project| limits.get(&project.id).map(|limit| (project, *limit)))
        .collect();
    let mut totals: BTreeMap<String, f64> = BTreeMap::new();
    for cost in costs.values() {
        let Some(cwd) = cost.cwd.as_deref() else {
            continue;
        };
        let Some(project) = project_for(cwd, &limited) else {
            continue;
        };
        let Some((_, limit)) = limited.iter().find(|(item, _)| item.id == project.id) else {
            continue;
        };
        if cost.at > now
            || spend_period_key(cost.at, limit.period) != spend_period_key(now, limit.period)
        {
            continue;
        }
        *totals.entry(project.id.clone()).or_insert(0.0) += cost.usd;
    }
    totals
}
