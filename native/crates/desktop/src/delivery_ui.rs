//! The Delivery layout's rows: the pull requests of the signed-in providers and the assigned work items, with the words the
//! screen shows for their states, and the merge-when-green gate. Pure, so the rows and the gate are tested without a window.

use dawsha_devops::model::{PipelineStatus, ProviderKind, PullRequest, ReviewerVote, WorkItem};

/// The sentence shown while the first read runs.
pub const LOADING_TEXT: &str = "Loading pull requests…";
/// The sentence shown when no pull request is open for the signed-in accounts.
pub const NO_PULL_REQUESTS: &str = "No open pull requests to show.";
/// The sentence shown when no work item is assigned.
pub const NO_WORK_ITEMS: &str = "No assigned work items to show.";
/// The title of the merge-when-green confirm.
pub const MERGE_TITLE: &str = "Merge when the checks pass?";

/// The provider's name as the delivery screen shows it.
pub fn provider_text(provider: ProviderKind) -> &'static str {
    match provider {
        ProviderKind::Github => "GitHub",
        ProviderKind::Azure => "Azure DevOps",
    }
}

/// The words for a pipeline status.
pub fn pipeline_text(status: PipelineStatus) -> &'static str {
    match status {
        PipelineStatus::Failed => "Failed",
        PipelineStatus::Passed => "Passed",
        PipelineStatus::Running => "Running",
        PipelineStatus::Unknown => "No status",
    }
}

/// The words for a reviewer's vote, as the reviewers column shows them.
pub fn vote_text(vote: ReviewerVote) -> &'static str {
    match vote {
        ReviewerVote::Approve => "Approved",
        ReviewerVote::RequestChanges => "Changes requested",
        ReviewerVote::Comment => "Commented",
        ReviewerVote::Waiting => "Waiting",
        ReviewerVote::WaitingForAuthor => "Waiting for author",
    }
}

/// A pull request read from one project's provider, with the project it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliveryPr {
    pub folder: String,
    pub project: String,
    pub provider: Option<ProviderKind>,
    pub pr: PullRequest,
}

/// A work item read from one project's provider, with the project it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliveryItem {
    pub project: String,
    pub folder: String,
    pub provider: Option<ProviderKind>,
    pub item: WorkItem,
}

/// The "#id / project / provider" line under a title.
pub fn source_line(id: u64, project: &str, provider: Option<ProviderKind>) -> String {
    match provider {
        Some(kind) => format!("#{id} / {project} / {}", provider_text(kind)),
        None => format!("#{id} / {project}"),
    }
}

/// One pull request row of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrRow {
    pub folder: String,
    pub project: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub source: String,
    pub target: String,
    pub pipeline: PipelineStatus,
    pub reviewers: String,
    pub new_comments: u64,
    pub head_sha: String,
    pub provider: Option<ProviderKind>,
}

/// The reviewers column: "Name (approved), Other (waiting)", or a dash when nobody is asked.
pub fn reviewers_text(pr: &PullRequest) -> String {
    if pr.reviewers.is_empty() {
        return "—".to_string();
    }
    pr.reviewers
        .iter()
        .map(|reviewer| {
            format!(
                "{} ({})",
                reviewer.name,
                vote_text(reviewer.vote).to_lowercase()
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The rows of the pull request table, in the order they were read.
pub fn pr_rows(prs: &[DeliveryPr]) -> Vec<PrRow> {
    prs.iter()
        .map(|entry| PrRow {
            folder: entry.folder.clone(),
            project: entry.project.clone(),
            number: entry.pr.id,
            title: entry.pr.title.clone(),
            url: entry.pr.url.clone(),
            source: source_line(entry.pr.id, &entry.project, entry.provider),
            target: entry.pr.target.clone(),
            pipeline: entry.pr.pipeline,
            reviewers: reviewers_text(&entry.pr),
            new_comments: entry.pr.new_comments,
            head_sha: entry.pr.head_sha.clone(),
            provider: entry.provider,
        })
        .collect()
}

/// One work item row: its title, its line and its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRow {
    pub id: u64,
    pub title: String,
    pub source: String,
    pub state: String,
}

/// The rows of the assigned work items.
pub fn item_rows(items: &[DeliveryItem]) -> Vec<ItemRow> {
    items
        .iter()
        .map(|entry| ItemRow {
            id: entry.item.id,
            title: entry.item.title.clone(),
            source: source_line(entry.item.id, &entry.project, entry.provider),
            state: entry.item.state.clone(),
        })
        .collect()
}

/// The question the merge-when-green confirm asks. The message names the pull request and the command; the button names it too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeAsk {
    pub folder: String,
    pub number: u64,
    pub title: String,
    pub head_sha: String,
    pub body: String,
    pub confirm_label: String,
}

/// Whether a pull request can be merged from Dawsha: GitHub only, with a commit to guard the merge with.
pub fn can_merge(row: &PrRow) -> bool {
    row.provider == Some(ProviderKind::Github) && !row.head_sha.is_empty()
}

/// The confirm copy for merge-when-green on a row, or None when the row cannot be merged from Dawsha.
pub fn merge_ask(row: &PrRow) -> Option<MergeAsk> {
    if !can_merge(row) {
        return None;
    }
    let body = format!(
        "Once every check passes and GitHub says it can be merged, Dawsha will run \"gh pr merge {} --squash\" for PR #{} in {}. It never force-pushes.",
        row.number, row.number, row.project
    );
    Some(MergeAsk {
        folder: row.folder.clone(),
        number: row.number,
        title: MERGE_TITLE.to_string(),
        head_sha: row.head_sha.clone(),
        body,
        confirm_label: format!("Merge PR #{} when green", row.number),
    })
}

/// A merge the user agreed to, waiting for its checks to pass. It runs once, on the commit the user saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Armed {
    pub folder: String,
    pub number: u64,
    pub title: String,
    pub head_sha: String,
}

/// Whether an armed merge should run now: its checks passed on the same commit the user agreed to.
pub fn armed_is_due(armed: &Armed, rows: &[PrRow]) -> bool {
    rows.iter().any(|row| {
        row.number == armed.number
            && row.folder == armed.folder
            && row.head_sha == armed.head_sha
            && row.pipeline == PipelineStatus::Passed
    })
}

/// Whether an armed merge's pull request is still open in the read. One that closed or merged elsewhere is gone from it.
pub fn armed_still_open(armed: &Armed, rows: &[PrRow]) -> bool {
    rows.iter()
        .any(|row| row.number == armed.number && row.folder == armed.folder)
}

/// The line under the heading: loading, the first read's error, or nothing.
pub fn notice_text(loading: bool, has_rows: bool, error: Option<&str>) -> Option<String> {
    if loading && !has_rows {
        return Some(LOADING_TEXT.to_string());
    }
    error.filter(|text| !text.is_empty()).map(str::to_string)
}

/// The Delivery layout's state: the last read, the merge confirm and armed merge, and the cleanup dialog when it is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliveryState {
    pub loading: bool,
    pub prs: Vec<PrRow>,
    pub items: Vec<ItemRow>,
    pub item_sources: Vec<DeliveryItem>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub ask: Option<MergeAsk>,
    pub armed: Option<Armed>,
    pub merging: bool,
    pub cleanup: Option<crate::worktrees_ui::CleanupState>,
    pub detail: Option<crate::delivery_detail::DetailPane>,
    pub read_at: Option<std::time::Instant>,
    /// The work item and agent waiting for the user's choice.
    pub item_choice: Option<ItemAgentChoice>,
    /// The last agent chosen for a work item in this window.
    pub last_item_launcher: usize,
}

impl Default for DeliveryState {
    fn default() -> Self {
        Self {
            loading: false,
            prs: Vec::new(),
            items: Vec::new(),
            item_sources: Vec::new(),
            error: None,
            notice: None,
            ask: None,
            armed: None,
            merging: false,
            cleanup: None,
            detail: None,
            read_at: None,
            item_choice: None,
            last_item_launcher: DEFAULT_ITEM_LAUNCHER,
        }
    }
}

/// The launcher selected for a work-item session and its prompt preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemAgentChoice {
    /// The Delivery list row to start.
    pub item_index: usize,
    /// The selected launcher: Claude Code, Codex or Antigravity.
    pub launcher: usize,
    /// The prompt shown before the session starts.
    pub prompt: String,
    /// The dialog title.
    pub title: String,
}

/// Codex is Electron's fallback when a project has no default agent.
pub const DEFAULT_ITEM_LAUNCHER: usize = 2;

/// The launcher index selected by a work-item agent choice.
pub fn item_launcher(choice: ItemAgent) -> usize {
    match choice {
        ItemAgent::Claude => 1,
        ItemAgent::Codex => 2,
        ItemAgent::Antigravity => 3,
    }
}

/// An agent offered when starting a work-item session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemAgent {
    /// Claude Code.
    Claude,
    /// Codex.
    Codex,
    /// Antigravity.
    Antigravity,
}

/// A message of the Delivery layout and its dialogs.
#[derive(Clone, Debug)]
pub enum DeliveryMsg {
    Refresh,
    Loaded(crate::delivery_load::DeliveryLoad),
    AskMerge(usize),
    ConfirmMerge,
    CancelAsk,
    DisarmMerge,
    Merged(Result<String, String>),
    OpenCleanup,
    CleanupListed(Result<dawsha_workspace::CleanupList, String>),
    CleanupRefresh,
    CleanupRefreshed(Result<dawsha_workspace::CleanupList, String>),
    CleanupTick { path: String, on: bool },
    CleanupFilter(dawsha_workspace::WorktreeFilter),
    CleanupAll(bool),
    CleanupBranches(bool),
    CleanupPressed,
    CleanupConfirm,
    CleanupConfirmRisks,
    CleanupRemoved(Result<dawsha_workspace::CleanupOutcome, String>),
    CloseCleanup,
    StartItem(usize),
    ChooseItemAgent(ItemAgent),
    CancelItemAgent,
    OpenDetail(usize),
    DetailRead(Result<Box<dawsha_devops::model::PullRequestDetail>, String>),
    CloseDetail,
}
