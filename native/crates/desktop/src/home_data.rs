//! Home's data: today's work recap and today's and this week's usage, read off the window's thread. Each read keeps its own
//! error, so a failed recap never hides the usage and the other way round.

use crate::home::RefreshGate;
use crate::home_day::{recap_day, RecapDay};
use crate::home_pr::PrGate;
use crate::home_pr_load::PrLoad;
use crate::services::{usage_projects, UsageLocations};
use crate::usage_view::UsageView;
use dawsha_recap::work_commits::work_commit_changes;
use dawsha_recap::work_recap::{build_today_recap, TodayRecap};
use dawsha_recap::work_service::WorkService;
use dawsha_recap::work_worktrees::WorkProject;
use dawsha_sessions::recap::work_sources;
use dawsha_sessions::SessionHomes;
use dawsha_usage::report::UsageReport;
use dawsha_usage::service::UsageService;
use dawsha_usage::window::UsageRange;
use std::path::Path;
use std::sync::Arc;

/// The sentence shown when the sessions' folders cannot be found.
const NO_SESSIONS: &str = "Could not find your home folder.";
/// The sentence shown when the Dawsha data folder cannot be found.
const NO_DATA_FOLDER: &str = "Could not find the Dawsha data folder.";

/// Today's usage: the tiles of today and of the week, and the tokens of each hour today.
#[derive(Debug, Clone, PartialEq)]
pub struct HomeUsage {
    pub view: UsageView,
    /// Tokens used in each hour of today, from the first hour on.
    pub hourly: Vec<f64>,
}

/// What one reload read: the recap and the usage, each or its error.
#[derive(Debug, Clone)]
pub struct HomeLoad {
    pub recap: Result<TodayRecap, String>,
    /// Today's finished sessions, for the day timeline.
    pub day: Result<Vec<RecapDay>, String>,
    pub usage: Result<HomeUsage, String>,
}

/// What Home shows and what it has loaded so far.
#[derive(Default)]
pub struct HomeState {
    pub recap: Option<TodayRecap>,
    pub recap_error: Option<String>,
    pub usage: Option<HomeUsage>,
    pub usage_error: Option<String>,
    /// Today's finished sessions, for the day timeline.
    pub day: Vec<RecapDay>,
    pub day_error: Option<String>,
    /// The pull requests read last, or None before the first read finished.
    pub pr: Option<PrLoad>,
    /// Whether a pull request read is running.
    pub pr_loading: bool,
    pub pr_gate: PrGate,
    /// Whether a reload is running.
    pub loading: bool,
    pub gate: RefreshGate,
    /// The work report, kept between reloads so its cache works; None when the home folder is unknown.
    pub work: Option<Arc<WorkService>>,
}

/// Reads today's recap and the usage. Runs off the window's thread.
pub fn load_home(
    work: Option<&WorkService>,
    usage: Option<&UsageLocations>,
    now: i64,
    folders: &[String],
) -> HomeLoad {
    let (recap, day) = match read_recap(work, folders, now) {
        Ok((recap, items)) => (Ok(recap), Ok(items)),
        Err(error) => (Err(error.clone()), Err(error)),
    };
    HomeLoad {
        recap,
        day,
        usage: read_usage(usage, now, folders),
    }
}

/// The work service over the indexed sessions, or None when the home folder is unknown.
pub fn work_service(homes: Option<SessionHomes>) -> Option<WorkService> {
    homes.map(|homes| WorkService::new(work_sources(homes)))
}

fn read_recap(
    work: Option<&WorkService>,
    folders: &[String],
    now: i64,
) -> Result<(TodayRecap, Vec<RecapDay>), String> {
    let service = work.ok_or_else(|| NO_SESSIONS.to_string())?;
    let projects: Vec<WorkProject> = usage_projects(folders)
        .into_iter()
        .map(|project| WorkProject {
            id: project.id,
            name: project.name,
            folder: project.folder,
        })
        .collect();
    let data = service.recap_at(now, &projects, |folder, branch, start, end| {
        work_commit_changes(Path::new(folder), branch, start, end)
    })?;
    let day = data.report.items.iter().map(recap_day).collect();
    Ok((build_today_recap(Some(&data), now, |_| None), day))
}

fn read_usage(
    locations: Option<&UsageLocations>,
    now: i64,
    folders: &[String],
) -> Result<HomeUsage, String> {
    let loc = locations.ok_or_else(|| NO_DATA_FOLDER.to_string())?;
    let projects = usage_projects(folders);
    let mut service = UsageService::new(loc.history.clone());
    service.load();
    let today = service.report(&loc.homes, UsageRange::Today, now, &projects);
    let week = service.report(&loc.homes, UsageRange::Days7, now, &projects);
    Ok(HomeUsage {
        view: UsageView::build(&today, &week),
        hourly: hourly_tokens(&today),
    })
}

/// The tokens of every agent in each bucket of the report, in the report's order.
pub fn hourly_tokens(report: &UsageReport) -> Vec<f64> {
    report
        .buckets
        .iter()
        .map(|bucket| {
            [
                bucket.per_agent.claude.tokens,
                bucket.per_agent.codex.tokens,
                bucket.per_agent.agy.tokens,
            ]
            .iter()
            .sum()
        })
        .collect()
}
