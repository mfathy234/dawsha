//! The Usage page's reads and its CSV export. The files are read off the window's thread.

use super::cost::{self, CostMsg, CostState, CostTab};
use super::PageMsg;
use crate::app::{App, Msg};
use crate::services::now_millis;
use crate::usage_page::{self, Column, Metric, Reports, SharedService, Sort};
use dawsha_usage::agent::Project;
use dawsha_usage::csv::{export_file_name, ExportGrouping, ExportRange};
use dawsha_usage::service::ExportRequest;
use dawsha_usage::window::UsageRange;
use iced::Task;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(30);

/// A message of the Usage page.
#[derive(Debug, Clone)]
pub enum UsageMsg {
    Range(UsageRange),
    Cost(CostMsg),
    /// The read started under this number finished.
    Loaded(u64, Result<Box<Reports>, String>),
    Chart(Metric),
    SortProjects(Column),
    SortAgents(Column),
    /// Open the export dialog.
    AskExport,
    CancelExport,
    ExportRange(ExportRange),
    ExportGrouping(ExportGrouping),
    /// Ask where to save, then write the CSV file there.
    Save,
    /// The export finished; None when the save dialog was cancelled.
    Saved(Result<Option<PathBuf>, String>),
    Reveal,
    Revealed(Result<(), String>),
}

/// What the Usage page shows.
pub struct UsageState {
    pub range: UsageRange,
    pub reports: Option<Reports>,
    pub error: Option<String>,
    pub loading: bool,
    pub metric: Metric,
    pub cost: CostState,
    pub projects_sort: Sort,
    pub agents_sort: Sort,
    /// Whether the export dialog is open.
    pub asking: bool,
    pub export_range: ExportRange,
    pub export_grouping: ExportGrouping,
    pub exporting: bool,
    /// The file the last export wrote.
    pub saved: Option<PathBuf>,
    service: Option<SharedService>,
    request: u64,
    loaded_at: Option<Instant>,
}

impl Default for UsageState {
    fn default() -> Self {
        Self {
            range: UsageRange::Days7,
            reports: None,
            error: None,
            loading: false,
            metric: Metric::Tokens,
            cost: CostState::default(),
            projects_sort: Sort::default(),
            agents_sort: Sort::default(),
            asking: false,
            export_range: ExportRange::Month,
            export_grouping: ExportGrouping::DayProjectAgent,
            exporting: false,
            saved: None,
            service: None,
            request: 0,
            loaded_at: None,
        }
    }
}

pub(in crate::app) fn projects(app: &App) -> Vec<Project> {
    crate::app::sidebar::projects(app)
        .into_iter()
        .map(|project| Project {
            id: project.id,
            name: project.name,
            folder: project.folder,
        })
        .collect()
}

pub(in crate::app) fn service(app: &mut App) -> Option<(SharedService, dawsha_usage::scan::Homes)> {
    let locations = app.locations.usage.as_ref()?;
    let service = app
        .pages
        .usage
        .service
        .get_or_insert_with(|| usage_page::service(locations.history.clone()));
    Some((service.clone(), locations.homes.clone()))
}

/// Reads the report of the chosen range, unless that read is already running.
pub(super) fn read(app: &mut App) -> Task<Msg> {
    if app.pages.usage.loading {
        return Task::none();
    }
    let projects = projects(app);
    let Some((service, homes)) = service(app) else {
        app.pages.usage.error = Some("The Dawsha data folder is unknown.".into());
        return Task::none();
    };
    let state = &mut app.pages.usage;
    state.loading = true;
    state.request += 1;
    let (request, range) = (state.request, state.range);
    let now = now_millis();
    crate::work::perform(
        async move { usage_page::load(&service, &homes, range, now, &projects).map(Box::new) },
        move |result| Msg::Page(PageMsg::Usage(UsageMsg::Loaded(request, result))),
    )
}

pub(super) fn tick(app: &mut App) -> Task<Msg> {
    let stale = app
        .pages
        .usage
        .loaded_at
        .is_some_and(|at| at.elapsed() >= REFRESH);
    if stale && app.pages.usage.cost.tab == CostTab::Releases {
        let releases = cost::read_releases(app);
        Task::batch([releases, read(app)])
    } else if stale {
        read(app)
    } else {
        Task::none()
    }
}

pub(super) fn update(app: &mut App, message: UsageMsg) -> Task<Msg> {
    let state = &mut app.pages.usage;
    match message {
        UsageMsg::Range(range) => {
            if state.range == range {
                return Task::none();
            }
            state.range = range;
            state.reports = None;
            state.loading = false;
            state.cost.day = None;
            state.cost.session = 0;
            return read(app);
        }
        UsageMsg::Loaded(request, result) => {
            if request != state.request {
                return Task::none();
            }
            state.loading = false;
            state.loaded_at = Some(Instant::now());
            match result {
                Ok(reports) => {
                    state.reports = Some(*reports);
                    state.error = None;
                }
                Err(error) => state.error = Some(error),
            }
        }
        UsageMsg::Cost(message) => return cost::update(app, message),
        UsageMsg::Chart(metric) => state.metric = metric,
        UsageMsg::SortProjects(column) => state.projects_sort = state.projects_sort.next(column),
        UsageMsg::SortAgents(column) => state.agents_sort = state.agents_sort.next(column),
        UsageMsg::AskExport => state.asking = true,
        UsageMsg::CancelExport => {
            state.asking = false;
            state.cost.typing = None;
        }
        UsageMsg::ExportRange(range) => state.export_range = range,
        UsageMsg::ExportGrouping(grouping) => state.export_grouping = grouping,
        UsageMsg::Save => return save(app),
        UsageMsg::Saved(result) => {
            state.exporting = false;
            match result {
                Ok(Some(path)) => {
                    state.saved = Some(path);
                    state.asking = false;
                    state.error = None;
                }
                Ok(None) => {}
                Err(error) => {
                    state.asking = false;
                    state.error = Some(error);
                }
            }
        }
        UsageMsg::Reveal => {
            if let Some(path) = state.saved.clone() {
                return crate::work::perform(
                    async move { crate::services::reveal_usage_export(&path) },
                    |result| Msg::Page(PageMsg::Usage(UsageMsg::Revealed(result))),
                );
            }
        }
        UsageMsg::Revealed(result) => state.error = result.err(),
    }
    Task::none()
}

fn save(app: &mut App) -> Task<Msg> {
    if app.pages.usage.exporting {
        return Task::none();
    }
    let projects = projects(app);
    let Some((service, homes)) = service(app) else {
        return Task::none();
    };
    let state = &mut app.pages.usage;
    state.exporting = true;
    state.saved = None;
    let request = ExportRequest {
        range: state.export_range,
        grouping: state.export_grouping,
    };
    let now = now_millis();
    crate::work::perform(
        async move {
            let Some(chosen) = rfd::AsyncFileDialog::new()
                .set_title("Export usage")
                .set_file_name(export_file_name(request.range, now))
                .add_filter("CSV", &["csv"])
                .save_file()
                .await
            else {
                return Ok(None);
            };
            let path = chosen.path().to_path_buf();
            let mut service = service
                .lock()
                .map_err(|_| "Could not write the CSV file.".to_string())?;
            service.load();
            service.export_to(&homes, &path, request, now, &projects)?;
            Ok(Some(path))
        },
        |result| Msg::Page(PageMsg::Usage(UsageMsg::Saved(result))),
    )
}
