//! Home's data: today's work recap and today's and this week's usage, read off the window's thread. Each read keeps its own
//! error, so a failed recap never hides the usage and the other way round.

use crate::home::RefreshGate;
use crate::home_day::{recap_day, RecapDay};
use crate::home_layout::HomeLayout;
use crate::home_pr::PrGate;
use crate::home_pr_load::PrLoad;
use crate::project_picture::Picture;
use crate::services::{usage_projects, UsageLocations};
use crate::usage_view::UsageView;
use dawsha_recap::work_commits::work_commit_changes;
use dawsha_recap::work_dashboard::{WorkPeriod, WorkReport};
use dawsha_recap::work_recap::{build_today_recap, TodayRecap};
use dawsha_recap::work_service::WorkService;
use dawsha_recap::work_worktrees::WorkProject;
use dawsha_sessions::recap::work_sources;
use dawsha_sessions::SessionHomes;
use dawsha_usage::report::UsageReport;
use dawsha_usage::service::UsageService;
use dawsha_usage::window::UsageRange;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The sentence shown when the sessions' folders cannot be found.
const NO_SESSIONS: &str = "Could not find your home folder.";
/// The sentence shown when the Dawsha data folder cannot be found.
const NO_DATA_FOLDER: &str = "Could not find the Dawsha data folder.";
const REPORT_REFRESH: [Duration; 3] = [
    Duration::from_secs(10 * 60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
];

/// Whether each report is due, in yesterday, this week, last week order.
pub fn reports_due(
    now: Instant,
    requested_at: [Option<Instant>; 3],
    has_reports: bool,
) -> [bool; 3] {
    std::array::from_fn(|index| {
        !has_reports
            || requested_at[index]
                .is_none_or(|previous| now.duration_since(previous) >= REPORT_REFRESH[index])
    })
}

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
    /// Yesterday, this week, and last week's work report.
    pub reports: Result<[WorkReport; 3], String>,
    /// Home's project and worktree grouping.
    pub project_groups: HashMap<String, dawsha_recap::work_worktrees::ProjectGroup>,
    /// Detected folder icon labels.
    pub detected_icons: Result<HashMap<String, Option<String>>, String>,
    /// Confined selected or detected image paths, ready for the project sidebar.
    pub icon_paths: HashMap<String, Option<Picture>>,
}

/// What Home asks about before it changes the cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeAsk {
    Reset,
    Remove(&'static str),
    Preset(&'static str),
}

/// A change to the cards that can be taken back.
#[derive(Debug, Clone)]
pub struct HomeUndo {
    pub text: String,
    pub before: HomeLayout,
    pub until: Instant,
}

/// What the person is doing on the board right now.
#[derive(Debug, Default)]
pub struct HomeBoard {
    /// Whether the cards can be shown, hidden and moved.
    pub editing: bool,
    /// The card being resized and the size it had when its corner was taken.
    pub resizing: Option<(String, u16, u16)>,
    /// The times typed in "Customize Pip" while it is open.
    pub pip_dialog: Option<(String, String)>,
    /// The question about the cards that is open.
    pub ask: Option<HomeAsk>,
    /// The card the keys move and resize while Home is customized.
    pub selected: Option<&'static str>,
    /// The arrangement as it was when a drag or a resize began.
    pub before: Option<HomeLayout>,
    /// The last change to the cards, while it can still be undone.
    pub undo: Option<HomeUndo>,
    /// The card being dragged.
    pub dragged: Option<String>,
    /// The agent the day is narrowed to.
    pub day_agent: Option<crate::pane::Kind>,
    /// Whether the day's agent menu is open.
    pub day_menu: bool,
}

/// What the to-do, note and Pick up cards hold.
#[derive(Default)]
pub struct HomeCards {
    pub todo_draft: String,
    pub todo_project: Option<String>,
    pub todo_menu: bool,
    pub note: iced::widget::text_editor::Content,
    /// The day the note is for.
    pub note_day: String,
    /// Past conversations, or None before the first read.
    pub resume: Option<Vec<crate::app::ResumeEntry>>,
    pub resume_loading: bool,
    pub resume_at: Option<Instant>,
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
    /// Reports for yesterday, this week, and last week.
    pub reports: Option<[WorkReport; 3]>,
    /// Why the work reports could not be read.
    pub reports_error: Option<String>,
    /// The last request time for yesterday, this week and last week, respectively.
    pub report_requested_at: [Option<std::time::Instant>; 3],
    /// Worktree ownership for recent folders.
    pub project_groups: HashMap<String, dawsha_recap::work_worktrees::ProjectGroup>,
    /// Detected project icons, by recent folder.
    pub detected_icons: HashMap<String, Option<String>>,
    /// Confined selected or detected image paths, loaded off the window thread.
    pub icon_paths: HashMap<String, Option<Picture>>,
    /// Why a project icon could not be inspected.
    pub icons_error: Option<String>,
    /// A background read of project pictures is running.
    pub icons_busy: bool,
    /// Project whose icon controls are open in the Home settings popover.
    pub project_settings: Option<String>,
    /// Home's focus timer; it runs while any page is shown.
    pub focus: crate::focus_timer::FocusTimer,
    /// What the to-do, note and Pick up cards hold.
    pub cards: HomeCards,
    /// The pull requests read last, or None before the first read finished.
    pub pr: Option<PrLoad>,
    /// Whether a pull request read is running.
    pub pr_loading: bool,
    pub pr_gate: PrGate,
    /// Customizing, dragging and the day's agent filter.
    pub board: HomeBoard,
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
    cached_reports: Option<&[WorkReport; 3]>,
    reports_due: [bool; 3],
    selected_icons: &BTreeMap<String, String>,
) -> HomeLoad {
    let (recap, day) = match read_recap(work, folders, now) {
        Ok((recap, items)) => (Ok(recap), Ok(items)),
        Err(error) => (Err(error.clone()), Err(error)),
    };
    crate::home_clock::read_system_format();
    crate::home_limits::remember_installed(&std::env::var_os("PATH").unwrap_or_default());
    HomeLoad {
        recap,
        day,
        usage: read_usage(usage, now, folders),
        reports: read_reports(work, folders, cached_reports, reports_due),
        project_groups: project_groups(folders),
        detected_icons: detect_icons(folders),
        icon_paths: detect_icon_paths(folders, selected_icons),
    }
}

/// Resolves each selected or detected icon independently, ignoring one project's failures.
pub fn detect_icon_paths(
    folders: &[String],
    selected: &BTreeMap<String, String>,
) -> HashMap<String, Option<Picture>> {
    folders
        .iter()
        .map(|folder| {
            let path = crate::project_icons::resolved_icon_path(
                folder,
                selected.get(folder).map(String::as_str),
            );
            (
                folder.clone(),
                path.and_then(|path| crate::project_picture::load(&path)),
            )
        })
        .collect()
}

fn project_groups(
    folders: &[String],
) -> HashMap<String, dawsha_recap::work_worktrees::ProjectGroup> {
    let projects: Vec<WorkProject> = usage_projects(folders)
        .into_iter()
        .map(|project| WorkProject {
            id: project.id,
            name: project.name,
            folder: project.folder,
        })
        .collect();
    dawsha_recap::work_worktrees::group_worktree_projects(
        &projects,
        dawsha_recap::work_worktrees::main_checkout_of,
    )
}

/// Detects each recent project's icon independently, preserving other folders when one is unreadable.
pub fn detect_icons(folders: &[String]) -> Result<HashMap<String, Option<String>>, String> {
    Ok(folders
        .iter()
        .map(|folder| {
            (
                folder.clone(),
                crate::project_icons::detected_icon_label(folder)
                    .ok()
                    .flatten(),
            )
        })
        .collect())
}

pub(crate) fn read_reports(
    work: Option<&WorkService>,
    folders: &[String],
    cached: Option<&[WorkReport; 3]>,
    due: [bool; 3],
) -> Result<[WorkReport; 3], String> {
    if due.iter().all(|read| !read) {
        return cached
            .cloned()
            .ok_or_else(|| "Work reports are not ready yet.".to_string());
    }
    let service = work.ok_or_else(|| NO_SESSIONS.to_string())?;
    let projects: Vec<WorkProject> = usage_projects(folders)
        .into_iter()
        .map(|project| WorkProject {
            id: project.id,
            name: project.name,
            folder: project.folder,
        })
        .collect();
    let periods = [
        (WorkPeriod::Today, -1),
        (WorkPeriod::Week, 0),
        (WorkPeriod::Week, -1),
    ];
    let mut reports = Vec::with_capacity(3);
    for (index, (period, offset)) in periods.into_iter().enumerate() {
        let report = if due[index] {
            service.report(period, &projects, offset)?
        } else {
            cached
                .and_then(|reports| reports.get(index))
                .cloned()
                .ok_or_else(|| "Work reports are not ready yet.".to_string())?
        };
        reports.push(report);
    }
    let mut reports = reports.into_iter();
    let yesterday = reports
        .next()
        .ok_or_else(|| "Could not read yesterday's work report.".to_string())?;
    let this_week = reports
        .next()
        .ok_or_else(|| "Could not read this week's work report.".to_string())?;
    let last_week = reports
        .next()
        .ok_or_else(|| "Could not read last week's work report.".to_string())?;
    Ok([yesterday, this_week, last_week])
}

/// The work service over the indexed sessions, or None when the home folder is unknown.
/// With `usage`, long transcripts keep how far they were read beside the usage history.
pub fn work_service(
    homes: Option<SessionHomes>,
    usage: Option<&UsageLocations>,
) -> Option<WorkService> {
    let state = usage
        .and_then(|usage| usage.history.parent())
        .filter(|folder| !folder.as_os_str().is_empty())
        .map(|folder| folder.join(dawsha_usage::service::STATE_FOLDER));
    homes.map(|homes| {
        let service = WorkService::new(work_sources(homes));
        match state {
            Some(folder) => service.with_state_dir(folder),
            None => service,
        }
    })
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
