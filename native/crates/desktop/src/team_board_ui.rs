//! Team Board state, window messages and the grouped rows shown by the Board view.

use crate::board_load::{BoardPlan, BoardRead, Source};
pub use crate::team_board_rows::{detail_line, pr_lane, row_order, work_stage, Pill, RowKey};
use crate::team_board_text::build_value;
use dawsha_devops::directory::DevopsProject;
use dawsha_devops::model::{BoardScope, Deployment, ProviderKind, PullRequest, WorkItem};

/// The id of the Board's scrolling page.
pub const SCROLL_ID: &str = "board-scroll";
/// The id of the Board's search box, so "/" can jump to it.
pub const SEARCH_ID: &str = "board-search";

/// Which half of the Team Board is visible.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BoardTab {
    /// Pull requests authored by or assigned to the account.
    #[default]
    PullRequests,
    /// Team stories and tasks.
    Items,
}

/// Pull request visibility filter from the Board's PR tab.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PrShow {
    /// Every pull request returned by the provider.
    #[default]
    Everything,
    /// Pull requests assigned to the current account for review.
    AskedToReview,
    /// Pull requests authored by the current account.
    Mine,
}

/// One provider project's data for the Team Board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardProject {
    /// Stable project id from the connected project directory.
    pub id: String,
    /// Project name shown in row metadata.
    pub name: String,
    /// The repository folder used for work item sessions.
    pub folder: String,
    /// Provider that returned these rows.
    pub provider: ProviderKind,
    /// Pull requests authored by or assigned to the signed-in account.
    pub prs: Vec<PullRequest>,
    /// Stories and tasks returned for the selected scope.
    pub items: Vec<WorkItem>,
    /// Latest status for each deployment environment.
    pub deployments: Vec<Deployment>,
    /// Read issues retained alongside successful sections.
    pub error: Option<String>,
}

/// A single result from the connected providers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeamBoardData {
    /// Provider projects included in the snapshot.
    pub projects: Vec<BoardProject>,
    /// A folder or directory level error that prevents all sections loading.
    pub error: Option<String>,
    /// Folders that were left out of the read.
    pub note: Option<String>,
}

/// Data used to render each Board tab without doing work in a view function.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeamBoardViewModel {
    /// Visible connected projects, in provider directory order.
    pub projects: Vec<DevopsProject>,
    /// Visible pull requests with project names.
    pub prs: Vec<(String, String, PullRequest)>,
    /// Visible work items with project names.
    pub items: Vec<(String, String, WorkItem)>,
    /// Visible deployment results with project names.
    pub deployments: Vec<(String, Deployment)>,
    /// Current refresh or provider error text.
    pub error: Option<String>,
}

/// State owned by the Team Board window route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamBoardState {
    /// Work item query scope.
    pub scope: BoardScope,
    /// Monotonic request number used to ignore late provider replies.
    pub request: u64,
    /// Whether anything of the latest refresh is still coming.
    pub loading: bool,
    /// The folders are still being looked at, so what there is to read is not known.
    pub planning: bool,
    /// What the latest refresh reads.
    pub sources: Vec<Source>,
    /// The reads that have not answered yet.
    pub pending: Vec<Pending>,
    /// Pull requests, by project and number, seen for the first time: their lane is not known until their details are.
    pub unplaced: std::collections::BTreeSet<(String, u64)>,
    /// Most recent provider result.
    pub data: Option<TeamBoardData>,
    /// Last provider error.
    pub error: Option<String>,
    /// Work item lookup currently being read, with its request number.
    pub detail_request: Option<(u64, String, u64)>,
    /// Monotonic detail request number, separate from snapshot refreshes.
    pub detail_counter: u64,
    /// Loaded work item details.
    pub detail: Option<WorkItem>,
    /// The work item row that is open, by project and number.
    pub expanded: Option<(String, u64)>,
    /// Sections folded away.
    pub collapsed: std::collections::BTreeSet<&'static str>,
    /// Last completed provider refresh time for interval-based refreshes.
    pub read_at: Option<std::time::Instant>,
    /// The current text query across Board rows.
    pub query: String,
    /// Active Board tab.
    pub tab: BoardTab,
    /// Pull request authorship/review filter.
    pub pr_show: PrShow,
    /// Exact pull request author filter; empty means any author.
    pub pr_author: String,
    /// Project filter shared by both tabs; empty means all visible projects.
    pub project_filter: String,
    /// Work item assignee filter: me, everyone, unassigned, or a person name.
    pub item_person: String,
    /// Exact work item type filter; empty means every type.
    pub item_type: String,
    /// Pull request build filter: passed, failed, running or unknown; empty means any build.
    pub pr_build: String,
    /// The row the keyboard is on; the first row when it is not on the screen.
    pub selected: Option<RowKey>,
    /// The story or task row under the pointer.
    pub hovered: Option<RowKey>,
    /// The keyboard stands on the selected row's "Start a session".
    pub start_focus: bool,
    /// The filter pill whose menu is open.
    pub open_pill: Option<Pill>,
    /// The entry of the open menu the keyboard is on.
    pub menu_at: Option<usize>,
}

impl Default for TeamBoardState {
    fn default() -> Self {
        Self {
            scope: BoardScope::Sprint,
            request: 0,
            loading: false,
            planning: false,
            sources: Vec::new(),
            pending: Vec::new(),
            unplaced: std::collections::BTreeSet::new(),
            data: None,
            error: None,
            detail_request: None,
            detail_counter: 0,
            detail: None,
            expanded: None,
            collapsed: std::collections::BTreeSet::new(),
            read_at: None,
            query: String::new(),
            tab: BoardTab::PullRequests,
            pr_show: PrShow::Everything,
            pr_author: String::new(),
            project_filter: String::new(),
            item_person: "me".to_string(),
            item_type: String::new(),
            pr_build: String::new(),
            selected: None,
            hovered: None,
            start_focus: false,
            open_pill: None,
            menu_at: None,
        }
    }
}

/// A read the Board is waiting for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pending {
    /// A source's pull request list.
    Pulls(String),
    /// A group's stories and tasks.
    Items(String),
    /// One pull request's details, by source and number.
    Detail(String, u64),
}

/// A window event or result for the Team Board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TeamBoardMsg {
    /// Fold or unfold a section.
    ToggleSection(&'static str),
    /// Show everything again.
    ClearFilters,
    /// Put every filter pill of the open tab back.
    ClearPills,
    /// Build filter changed.
    PrBuildChanged(String),
    /// Open or close a filter pill's menu.
    TogglePill(Pill),
    /// Close the open filter menu.
    ClosePill,
    /// The pointer is on a story or task row.
    HoverRow(RowKey),
    /// The pointer left a story or task row.
    LeaveRow(RowKey),
    /// Open a work item in the browser.
    OpenUrl(String),
    /// User asked the current scope and deployments to refresh.
    Refresh,
    /// Search query changed.
    QueryChanged(String),
    /// Visible Board tab changed.
    TabChanged(BoardTab),
    /// Pull request visibility filter changed.
    PrShowChanged(PrShow),
    /// Pull request author filter changed.
    PrAuthorChanged(String),
    /// Project filter changed.
    ProjectChanged(String),
    /// Work item assignee filter changed.
    ItemPersonChanged(String),
    /// Work item type filter changed.
    ItemTypeChanged(String),
    /// User changed between the current sprint and all open items.
    ScopeChanged(BoardScope),
    /// What the Board showed last, read from disk.
    Cached(Option<Box<TeamBoardData>>),
    /// What there is to read, tagged with the refresh it belongs to.
    Planned {
        /// Request number captured before the folders were read.
        request: u64,
        /// The sources.
        result: Result<BoardPlan, String>,
    },
    /// One source's answer.
    Read {
        /// Request number captured before provider work began.
        request: u64,
        /// Provider result.
        read: BoardRead,
    },
    /// User opened the details for a work item.
    Lookup {
        /// Project id that owns the work item.
        project_id: String,
        /// Work item id requested by the user.
        id: u64,
    },
    /// Open a PR selected in the Board's Pull requests tab.
    OpenPullRequest {
        /// Project id owning the pull request.
        project_id: String,
        /// Pull request number.
        id: u64,
    },
    /// Start the existing work item session flow for a Board row.
    StartItem {
        /// Project id owning the work item.
        project_id: String,
        /// Work item id.
        id: u64,
    },
    /// Work item detail result, tagged with both request and project/item identity.
    DetailLoaded {
        /// Request number captured before provider work began.
        request: u64,
        /// Project id captured before provider work began.
        project_id: String,
        /// Work item id captured before provider work began.
        id: u64,
        /// Provider result.
        result: Result<Box<WorkItem>, String>,
    },
}

/// Creates the visible Board data without reading files or contacting providers.
pub fn view_model(state: &TeamBoardState, hidden_project_ids: &[String]) -> TeamBoardViewModel {
    let Some(data) = state.data.as_ref() else {
        return TeamBoardViewModel {
            error: state.error.clone(),
            ..TeamBoardViewModel::default()
        };
    };
    let visible = |project: &BoardProject| {
        !hidden_project_ids.contains(&project.id)
            && (state.project_filter.is_empty() || project.id == state.project_filter)
    };
    let projects = data
        .projects
        .iter()
        .filter(|project| visible(project))
        .map(|project| DevopsProject {
            id: project.id.clone(),
            name: project.name.clone(),
            provider: Some(project.provider),
            host: None,
            org: None,
        })
        .collect();
    // The search belongs to the open tab; the other tab's count does not follow it.
    let searched = |tab| {
        if state.tab == tab {
            state.query.to_lowercase()
        } else {
            String::new()
        }
    };
    let query = searched(BoardTab::PullRequests);
    let prs = data
        .projects
        .iter()
        .filter(|project| visible(project))
        .flat_map(|project| {
            project
                .prs
                .iter()
                .filter(|pull| {
                    query.is_empty()
                        || (pull.title.to_lowercase().contains(&query)
                            || pull.id.to_string().contains(&query)
                            || pull.author.to_lowercase().contains(&query)
                            || pull.branch.to_lowercase().contains(&query)
                            || project.name.to_lowercase().contains(&query))
                })
                .filter(|pull| match state.pr_show {
                    PrShow::Everything => true,
                    PrShow::AskedToReview => {
                        pull.waiting_on_me || pull.reviewers.iter().any(|reviewer| reviewer.is_me)
                    }
                    PrShow::Mine => pull.is_mine,
                })
                .filter(|pull| state.pr_author.is_empty() || pull.author == state.pr_author)
                .filter(|pull| {
                    state.pr_build.is_empty() || build_value(pull.pipeline) == state.pr_build
                })
                .cloned()
                .map(|pull| (project.id.clone(), project.name.clone(), pull))
        })
        .collect();
    let query = searched(BoardTab::Items);
    // Repositories of one Azure project list the same stories: each stands once.
    let mut seen = std::collections::BTreeSet::new();
    let items = data
        .projects
        .iter()
        .filter(|project| visible(project))
        .flat_map(|project| {
            project
                .items
                .iter()
                .filter(|item| {
                    let person_matches = match state.item_person.as_str() {
                        "everyone" => true,
                        "unassigned" => item.assigned_to.is_none(),
                        "me" => item.mine == Some(true),
                        person => item.assigned_to.as_deref() == Some(person),
                    };
                    person_matches
                        && (state.item_type.is_empty()
                            || item.item_type.as_deref() == Some(state.item_type.as_str()))
                        && (query.is_empty()
                            || item.title.to_lowercase().contains(&query)
                            || item.id.to_string().contains(&query)
                            || item.state.to_lowercase().contains(&query)
                            || item
                                .assigned_to
                                .as_deref()
                                .is_some_and(|person| person.to_lowercase().contains(&query))
                            || project.name.to_lowercase().contains(&query))
                })
                .cloned()
                .map(|item| (project.id.clone(), project.name.clone(), item))
        })
        .filter(|(_, _, item)| item.url.clone().is_none_or(|url| seen.insert(url)))
        .collect();
    let deployments = data
        .projects
        .iter()
        .filter(|project| visible(project))
        .flat_map(|project| {
            project
                .deployments
                .iter()
                .cloned()
                .map(|deployment| (project.name.clone(), deployment))
        })
        .collect();
    TeamBoardViewModel {
        projects,
        prs,
        items,
        deployments,
        error: state.error.clone().or_else(|| data.error.clone()),
    }
}
