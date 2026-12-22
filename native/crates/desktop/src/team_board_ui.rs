//! Team Board state, window messages and the grouped rows shown by the Board view.

use dawsha_devops::directory::DevopsProject;
use dawsha_devops::model::{BoardScope, Deployment, ProviderKind, PullRequest, WorkItem};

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
    /// Whether the latest snapshot is still loading.
    pub loading: bool,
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
}

impl Default for TeamBoardState {
    fn default() -> Self {
        Self {
            scope: BoardScope::Sprint,
            request: 0,
            loading: false,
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
        }
    }
}

/// A window event or result for the Team Board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TeamBoardMsg {
    /// Fold or unfold a section.
    ToggleSection(&'static str),
    /// Show everything again.
    ClearFilters,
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
    /// Provider snapshot result, tagged with the scope and request it belongs to.
    Loaded {
        /// Request number captured before provider work began.
        request: u64,
        /// Scope captured before provider work began.
        scope: BoardScope,
        /// Provider result.
        result: Result<TeamBoardData, String>,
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
    let query = state.query.to_lowercase();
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
                .cloned()
                .map(|pull| (project.id.clone(), project.name.clone(), pull))
        })
        .collect();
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

/// The Electron Board's PR lane, or none when the PR is not in its review workflow.
pub fn pr_lane(pull: &PullRequest) -> Option<&'static str> {
    let requested_changes = pull.reviewers.iter().any(|reviewer| {
        !reviewer.is_me && reviewer.vote == dawsha_devops::model::ReviewerVote::RequestChanges
    });
    let needs_reply = pull.unread_since_mine > 0
        && (pull.is_mine || pull.reviewers.iter().any(|reviewer| reviewer.is_me));
    if pull.waiting_on_me
        || (pull.is_mine
            && (pull.pipeline == dawsha_devops::model::PipelineStatus::Failed || requested_changes))
        || needs_reply
    {
        return Some("Needs you");
    }
    if pull.last_comment_by_me
        || pull.reviewers.iter().any(|reviewer| {
            reviewer.is_me && reviewer.vote != dawsha_devops::model::ReviewerVote::Waiting
        })
    {
        return Some("Waiting on others");
    }
    let passing = !matches!(
        pull.pipeline,
        dawsha_devops::model::PipelineStatus::Failed
            | dawsha_devops::model::PipelineStatus::Running
    );
    if pull.is_mine
        && passing
        && !requested_changes
        && pull.reviewers.iter().all(|reviewer| {
            reviewer.is_me || reviewer.vote == dawsha_devops::model::ReviewerVote::Approve
        })
    {
        return Some("Ready to merge");
    }
    None
}

/// The detail line of a Board row. Each part is isolated, so a right-to-left name cannot reorder the line round it.
pub fn detail_line(parts: &[String]) -> String {
    let isolated: Vec<String> = parts
        .iter()
        .map(|part| format!("\u{2068}{part}\u{2069}"))
        .collect();
    isolated.join(" · ")
}

/// "User Story #7", or only the number while the story is not on the Board.
pub fn linked_item_label(id: u64, item: Option<&WorkItem>) -> String {
    match item.and_then(|item| item.item_type.as_deref()) {
        Some(kind) => format!("{kind} #{id}"),
        None => format!("#{id}"),
    }
}

/// "PR #42 Failed", or "PR #42" while the pull request is not in the list.
pub fn linked_pr_text(id: u64, pull: Option<&PullRequest>) -> String {
    match pull {
        Some(pull) => format!(
            "PR #{id} {}",
            crate::delivery_ui::pipeline_text(pull.pipeline)
        ),
        None => format!("PR #{id}"),
    }
}

/// The grouped Team Board stage for a provider's work item state.
pub fn work_stage(state: &str) -> &'static str {
    match state.trim().to_ascii_lowercase().as_str() {
        "active" | "in progress" | "doing" | "committed" | "started" => "In progress",
        "resolved" | "in review" | "ready for test" | "testing" | "ready" => {
            "Resolved, waiting to close"
        }
        _ => "To do",
    }
}
