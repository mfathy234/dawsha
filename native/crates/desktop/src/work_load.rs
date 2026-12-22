//! One read of the Work page, made off the window's thread: the report of the shown period, today's recap with its
//! costs, and the folder each session ran in.

use crate::services::usage_projects;
use dawsha_core::local_path::is_local;
use dawsha_recap::work_commits::work_commit_changes;
use dawsha_recap::work_dashboard::{WorkItem, WorkPeriod, WorkReport};
use dawsha_recap::work_recap::{build_today_recap, TodayRecap};
use dawsha_recap::work_service::WorkService;
use dawsha_recap::work_worktrees::{
    group_worktree_projects, main_checkout_of, ProjectGroup, WorkProject,
};
use dawsha_usage::service::UsageService;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The report of one period and the folder of each of its items.
#[derive(Debug, Clone)]
pub struct WorkRead {
    pub report: WorkReport,
    pub folders: HashMap<String, String>,
}

/// The answer of one read; each part fails on its own.
#[derive(Debug, Clone)]
pub struct WorkLoad {
    pub report: Result<WorkRead, String>,
    pub recap: Result<TodayRecap, String>,
}

/// What one read needs.
pub struct WorkRequest {
    pub period: WorkPeriod,
    pub offset: i64,
    pub folders: Vec<String>,
    pub names: BTreeMap<String, String>,
    /// The usage history file holding the cost each session reported.
    pub history: Option<PathBuf>,
    pub now: i64,
}

/// The saved folders that may be read: network ones are never touched.
fn projects(request: &WorkRequest) -> Vec<WorkProject> {
    let local: Vec<String> = request
        .folders
        .iter()
        .filter(|folder| is_local(Path::new(folder)))
        .cloned()
        .collect();
    usage_projects(&local)
        .into_iter()
        .map(|project| WorkProject {
            name: request
                .names
                .get(&project.folder)
                .cloned()
                .unwrap_or(project.name),
            id: project.id,
            folder: project.folder,
        })
        .collect()
}

/// The folder a session ran in: the worktree's own project folder, else the project it counts under.
pub fn item_folder(item: &WorkItem, groups: &HashMap<String, ProjectGroup>) -> String {
    groups
        .iter()
        .find(|(_, group)| {
            item.worktree.is_some()
                && group.root_id == item.project_id
                && group.worktree == item.worktree
        })
        .map_or_else(|| item.project_id.clone(), |(folder, _)| folder.clone())
}

fn read_report(
    service: &WorkService,
    request: &WorkRequest,
    projects: &[WorkProject],
) -> Result<WorkRead, String> {
    let report = service.report_at(request.now, request.period, projects, request.offset)?;
    let groups = group_worktree_projects(projects, main_checkout_of);
    let folders = report
        .items
        .iter()
        .map(|item| (item.id.clone(), item_folder(item, &groups)))
        .collect();
    Ok(WorkRead { report, folders })
}

fn read_recap(
    service: &WorkService,
    request: &WorkRequest,
    projects: &[WorkProject],
) -> Result<TodayRecap, String> {
    let data = service.recap_at(request.now, projects, |folder, branch, start, end| {
        work_commit_changes(Path::new(folder), branch, start, end)
    })?;
    let costs = request.history.as_ref().map(|path| {
        let mut usage = UsageService::new(path.clone());
        usage.load();
        usage
    });
    Ok(build_today_recap(Some(&data), request.now, |item| {
        let session = item.id.split_once(':')?.1;
        let cost = costs.as_ref()?.history().costs.get(session)?.usd;
        (cost > 0.0).then_some(cost)
    }))
}

/// Reads the page. Runs off the window's thread.
pub fn load_work(service: Option<&WorkService>, request: &WorkRequest) -> WorkLoad {
    crate::home_clock::read_system_format();
    let Some(service) = service else {
        let error = "The session folders are not known.".to_string();
        return WorkLoad {
            report: Err(error.clone()),
            recap: Err(error),
        };
    };
    let projects = projects(request);
    WorkLoad {
        report: read_report(service, request, &projects),
        recap: read_recap(service, request, &projects),
    }
}
