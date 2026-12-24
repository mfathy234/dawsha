//! The Delivery layout's rows: the pull requests of the signed-in providers and the assigned work items, with the words the
//! screen shows for their states, and the merge-when-green gate. Pure, so the rows and the gate are tested without a window.

use crate::board_load::{BoardPlan, BoardRead, Source};
use crate::team_board_ui::{BoardProject, Pending, TeamBoardData};
use dawsha_devops::flow::Overview as PrOverview;
use dawsha_devops::model::{PipelineStatus, ProviderKind, PullRequest, ReviewerVote, WorkItem};
use iced::widget::text_editor;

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
#[derive(Debug)]
pub struct DeliveryState {
    pub loading: bool,
    /// Monotonic request number used to ignore late provider replies.
    pub request: u64,
    /// The folders are still being looked at, so what there is to read is not known.
    pub planning: bool,
    /// What the latest refresh reads.
    pub sources: Vec<Source>,
    /// The reads that have not answered yet.
    pub pending: Vec<Pending>,
    /// What each source last answered; the rows are built from it.
    pub projects: Vec<BoardProject>,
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
    /// Monotonic id for review requests, kept across close and reopen of the same pull request.
    pub review_request: u64,
    /// Current-branch PR overview and create form.
    pub pr_tool: PrToolState,
    /// PR and agent choice waiting before its worktree session starts.
    pub pr_choice: Option<PrAgentChoice>,
    /// Whether review diffs are shown side by side.
    pub review_split: bool,
    /// The review comment box.
    pub review_editor: text_editor::Content,
    /// Unsent drafts of the reviews left earlier, by folder and number.
    pub kept_drafts: std::collections::BTreeMap<(String, u64), KeptDrafts>,
}

/// A review's unsent drafts and its open comment box.
pub type KeptDrafts = (
    Vec<crate::delivery_review::Draft>,
    Option<crate::delivery_review::Draft>,
);

/// State of the current branch's Pull request tool.
#[derive(Clone, Debug, Default)]
pub struct PrToolState {
    /// Whether the tool page is open.
    pub open: bool,
    /// Whether an overview read or create action is running.
    pub busy: bool,
    /// Last current-branch overview returned by gh.
    pub overview: Option<PrOverview>,
    /// Title entered for a new pull request.
    pub title: String,
    /// Description entered for a new pull request.
    pub body: String,
    /// Multiline description editor, preserving its caret and selection across frames.
    pub body_editor: text_editor::Content,
    /// Target branch, or empty to use the provider default.
    pub base: String,
    /// Whether the new pull request should be a draft.
    pub draft: bool,
    /// Result message or validation problem.
    pub notice: Option<String>,
    /// Request id used to ignore answers for a closed tool or changed folder.
    pub request: u64,
    /// The project folder the form's text was written for.
    pub folder: String,
    /// Set when the form was opened from a reply, which names its own folder.
    pub card_folder: Option<String>,
    /// Whether the person typed into the form.
    pub typed: bool,
    /// The pull request just created: the message and its link.
    pub created: Option<(String, Option<String>)>,
}

impl PrToolState {
    /// Empties the form, keeping the rest.
    pub fn reset_form(&mut self) {
        self.title.clear();
        self.body.clear();
        self.body_editor = text_editor::Content::new();
        self.base.clear();
        self.draft = false;
        self.typed = false;
    }

    /// Forgets everything of the project the tool showed before and starts on `folder`.
    pub fn reset(&mut self, folder: &str) {
        self.reset_form();
        self.card_folder = self.card_folder.take().filter(|_| !folder.is_empty());
        self.folder = folder.to_string();
        self.overview = None;
        self.notice = None;
        self.created = None;
    }
}

/// Values needed to render the current branch PR tool without provider work in the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrToolViewModel {
    /// Whether controls should be disabled while work is running.
    pub busy: bool,
    /// Whether the create form should be shown.
    pub can_create: bool,
    /// Headline shown for a ready overview.
    pub headline: String,
}

/// Applies a PR tool message when its folder and request still match the active window state.
pub fn apply_pr_tool_message(
    state: &mut PrToolState,
    folder: &str,
    current_folder: Option<&str>,
    message: DeliveryMsg,
) -> bool {
    match message {
        DeliveryMsg::PrTitle(value) => {
            state.title = value;
            state.typed = true;
        }
        DeliveryMsg::PrBody(value) => {
            state.typed = true;
            state.body = value.clone();
            state.body_editor = text_editor::Content::with_text(&value);
        }
        DeliveryMsg::PrBodyEdit(action) => {
            state.typed |= action.is_edit();
            state.body_editor.perform(action);
            state.body = state.body_editor.text();
        }
        DeliveryMsg::PrBase(value) => state.base = value,
        DeliveryMsg::PrDraft(value) => state.draft = value,
        DeliveryMsg::PrOverviewRead {
            folder: result_folder,
            request,
            overview,
        } => {
            if current_folder != Some(folder)
                || result_folder != folder
                || !state.open
                || request != state.request
            {
                return false;
            }
            state.busy = false;
            if let dawsha_devops::flow::Overview::Ready { branch, pr, .. } = &overview {
                if pr.is_none() && state.title.is_empty() {
                    state.title = branch_title(branch);
                }
            }
            state.overview = Some(overview);
        }
        _ => return false,
    }
    true
}

/// Builds the labels and available action for the current branch PR screen.
pub fn pr_tool_view_model(state: &PrToolState) -> PrToolViewModel {
    let (can_create, headline) = match state.overview.as_ref() {
        Some(dawsha_devops::flow::Overview::Ready {
            branch, pr: None, ..
        }) => (true, format!("No pull request for {branch} yet.")),
        Some(dawsha_devops::flow::Overview::Ready { pr: Some(pr), .. }) => {
            (false, format!("#{} {}", pr.number, pr.title))
        }
        Some(dawsha_devops::flow::Overview::Unavailable { message, .. })
        | Some(dawsha_devops::flow::Overview::Failed { message }) => (false, message.clone()),
        None => (
            false,
            "Check the current branch for a pull request.".to_string(),
        ),
    };
    PrToolViewModel {
        busy: state.busy,
        can_create,
        headline,
    }
}

fn branch_title(branch: &str) -> String {
    let base = branch
        .strip_prefix("feature/")
        .or_else(|| branch.strip_prefix("fix/"))
        .or_else(|| branch.strip_prefix("bugfix/"))
        .or_else(|| branch.strip_prefix("chore/"))
        .or_else(|| branch.strip_prefix("hotfix/"));
    let text = base
        .map_or_else(|| branch.to_string(), str::to_string)
        .replace(['-', '_', '/'], " ");
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

impl DeliveryState {
    /// Advances the id shared by all PR review work, including after the detail pane is reopened.
    pub fn next_review_request(&mut self) -> u64 {
        self.review_request = self.review_request.saturating_add(1);
        self.review_request
    }
}

impl Default for DeliveryState {
    fn default() -> Self {
        Self {
            loading: false,
            request: 0,
            planning: false,
            sources: Vec::new(),
            pending: Vec::new(),
            projects: Vec::new(),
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
            review_request: 0,
            pr_tool: PrToolState::default(),
            pr_choice: None,
            review_split: false,
            review_editor: text_editor::Content::new(),
            kept_drafts: std::collections::BTreeMap::new(),
        }
    }
}

/// The launcher selected for a work-item session and its prompt preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemAgentChoice {
    /// The work item to start.
    pub source: DeliveryItem,
    /// The selected launcher: Claude Code, Codex or Antigravity.
    pub launcher: usize,
    /// The prompt shown before the session starts.
    pub prompt: String,
    /// The dialog title.
    pub title: String,
}

/// The PR detail and agent choice waiting before a PR worktree session starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrAgentChoice {
    /// Project folder containing the PR repository.
    pub folder: String,
    /// Pull request number used as the worktree source.
    pub number: u64,
    /// Pull request title shown in the dialog.
    pub title: String,
    /// Selected launcher index.
    pub launcher: usize,
    /// Prompt preview sent to the new session.
    pub prompt: String,
    /// Source branch.
    pub branch: String,
    /// Base branch.
    pub target: String,
    /// Commit hash guarded by the workspace PR fetch.
    pub head_sha: String,
    /// Provider of the pull request.
    pub provider: Option<ProviderKind>,
}

/// Codex is Dawsha 1's fallback when a project has no default agent.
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
    /// What the list showed last, read from disk.
    Cached(Option<Box<TeamBoardData>>),
    /// What there is to read, tagged with the refresh it belongs to.
    Planned {
        request: u64,
        result: Result<BoardPlan, String>,
    },
    /// One source's answer.
    Read {
        request: u64,
        read: BoardRead,
    },
    AskMerge(usize),
    ConfirmMerge,
    CancelAsk,
    DisarmMerge,
    Merged(Result<String, String>),
    OpenCleanup,
    CleanupListed(String, Result<dawsha_workspace::CleanupList, String>),
    CleanupRefresh,
    CleanupRefreshed(Result<dawsha_workspace::CleanupList, String>),
    CleanupTick {
        path: String,
        on: bool,
    },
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
    ReviewRefreshThreads,
    /// Fresh thread data returned for the PR and request that started the read.
    ReviewThreadsRead {
        /// Project folder the result belongs to.
        folder: String,
        /// Pull request number the result belongs to.
        number: u64,
        /// Monotonic request id used to reject late answers.
        request: u64,
        /// Threads returned by the provider.
        result: Result<Vec<dawsha_devops::model::ReviewThread>, String>,
    },
    /// Something done on the review screen.
    Review(crate::delivery_review::ReviewMsg),
    /// Refreshed PR detail after a successful write.
    ReviewDetailRead {
        /// Project folder the result belongs to.
        folder: String,
        /// Pull request number the result belongs to.
        number: u64,
        /// Monotonic request id used to reject late answers.
        request: u64,
        /// Updated PR detail from the provider.
        result: Result<Box<dawsha_devops::model::PullRequestDetail>, String>,
    },
    /// Open the current branch's pull request overview.
    OpenPrTool,
    /// Close the current branch pull request tool.
    ClosePrTool,
    /// Result of reading the current branch's PR overview.
    PrOverviewRead {
        /// Folder whose current branch was inspected.
        folder: String,
        /// Request id used to reject late results.
        request: u64,
        /// Overview result.
        overview: dawsha_devops::flow::Overview,
    },
    /// Edit the new pull request title.
    PrTitle(String),
    /// Edit the new pull request body.
    PrBody(String),
    /// Edit the multiline PR description.
    PrBodyEdit(text_editor::Action),
    /// Edit the new pull request base branch.
    PrBase(String),
    /// Toggle draft creation.
    PrDraft(bool),
    /// Create a pull request for the current branch.
    CreatePr,
    /// Result of creating a current branch pull request.
    PrCreated {
        /// Folder whose branch was submitted.
        folder: String,
        /// Request id used to reject late results.
        request: u64,
        /// Create result.
        result: dawsha_devops::flow::ActionResult,
    },
    /// Open the agent choice to start a session on this PR.
    StartPullRequest,
    /// Select an agent and create the PR worktree.
    ChoosePrAgent(ItemAgent),
    /// Close the PR agent choice.
    CancelPrAgent,
    CloseDetail,
    /// Drop the pull request draft written for another project.
    DiscardPrDraft,
    /// Open the pull request just created in the browser.
    OpenCreated,
}
