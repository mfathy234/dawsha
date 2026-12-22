//! DevOps data shared by the providers, the directory and the runtime (src/shared/devops.ts).

/// The two supported services.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderKind {
    Github,
    Azure,
}

impl ProviderKind {
    /// The name used in settings and token keys.
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::Github => "github",
            ProviderKind::Azure => "azure",
        }
    }
}

/// Whether an account can be used, and why not when it cannot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AccountState {
    Connected,
    SignedOut,
    CliMissing,
    MissingPermission,
    Unavailable,
}

/// How a connected account is reached: the CLI login or a saved token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Via {
    Cli,
    Token,
}

/// The state of one connected account, with the hints the settings page shows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccountStatus {
    pub provider: ProviderKind,
    pub host: String,
    pub org: Option<String>,
    pub state: AccountState,
    pub account: Option<String>,
    pub via: Option<Via>,
    pub command: Option<String>,
    pub has_token: bool,
    pub invalid_token: bool,
}

impl AccountStatus {
    /// A status with only the identity fields set; the provider fills in the rest.
    pub fn base(
        provider: ProviderKind,
        host: &str,
        org: Option<String>,
        state: AccountState,
    ) -> Self {
        Self {
            provider,
            host: host.to_owned(),
            org,
            state,
            account: None,
            via: None,
            command: None,
            has_token: false,
            invalid_token: false,
        }
    }
}

/// The result of a pipeline, build or check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PipelineStatus {
    Failed,
    Passed,
    Running,
    Unknown,
}

/// A vote a reviewer can submit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReviewVote {
    Approve,
    RequestChanges,
    Comment,
}

/// A reviewer's standing on a pull request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReviewerVote {
    Approve,
    RequestChanges,
    Comment,
    Waiting,
    WaitingForAuthor,
}

/// One reviewer, with whether it is the signed-in person.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reviewer {
    pub name: String,
    pub vote: ReviewerVote,
    pub is_me: bool,
}

/// A pull request as the list and the detail views show it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PullRequest {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub description: String,
    pub author: String,
    pub is_mine: bool,
    pub branch: String,
    pub target: String,
    pub head_sha: String,
    pub pipeline: PipelineStatus,
    pub reviewers: Vec<Reviewer>,
    pub waiting_on_me: bool,
    pub new_comments: u64,
    pub last_comment_by_me: bool,
    pub unread_since_mine: u64,
    pub notices: Vec<String>,
    /// The ids of the stories and issues this pull request is linked to.
    pub work_items: Vec<u64>,
}

/// The side of a diff a line comment sits on.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Side {
    /// The version of the line before the change.
    Left,
    /// The version of the line after the change.
    #[default]
    Right,
}

impl Side {
    /// The word the services use for the side.
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Left => "LEFT",
            Side::Right => "RIGHT",
        }
    }
}

/// A line in a file of the diff.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LineAnchor {
    pub path: String,
    pub line: u64,
    pub side: Side,
}

/// A line comment to submit with a review.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LineComment {
    pub anchor: LineAnchor,
    pub text: String,
}

/// One comment inside a review thread.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReviewComment {
    pub id: String,
    pub author: String,
    pub text: String,
    pub date: String,
}

/// A conversation on a pull request, anchored to a line when it has one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReviewThread {
    pub id: String,
    pub anchor: Option<LineAnchor>,
    pub outdated: bool,
    pub resolved: bool,
    pub comments: Vec<ReviewComment>,
}

/// One changed file. `too_large` files show no patch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReviewFile {
    pub path: String,
    pub patch: String,
    pub too_large: bool,
}

/// One build, workflow run or check on a pull request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pipeline {
    pub id: String,
    pub name: String,
    pub status: PipelineStatus,
    pub rerunnable: bool,
}

/// A pull request with its files, threads and pipelines.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PullRequestDetail {
    pub pull: PullRequest,
    pub files: Vec<ReviewFile>,
    pub threads: Vec<ReviewThread>,
    pub pipelines: Vec<Pipeline>,
}

/// A story, task, bug or issue.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WorkItem {
    pub id: u64,
    pub title: String,
    pub state: String,
    pub description: String,
    pub criteria: String,
    pub iteration: Option<String>,
    pub item_type: Option<String>,
    pub url: Option<String>,
    pub assigned_to: Option<String>,
    pub mine: Option<bool>,
    /// The ids of the pull requests the service links to this item.
    pub pull_requests: Vec<u64>,
}

/// Which work items the board asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoardScope {
    Sprint,
    Open,
}

/// The latest result of one environment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Deployment {
    pub environment: String,
    pub branch: String,
    pub status: String,
}

/// The text of the message shown when a request-changes review has nothing to show.
pub const REQUEST_CHANGES_TEXT: &str =
    "Add an overall comment or a line draft before requesting changes.";

/// Whether a thread id can be acted on. GitHub's issue and review ids are not review threads.
pub fn actionable_thread(provider: ProviderKind, id: &str) -> bool {
    !id.is_empty() && (provider != ProviderKind::Github || !is_github_summary_id(id))
}

fn is_github_summary_id(id: &str) -> bool {
    ["issue-", "review-"].iter().any(|prefix| {
        id.strip_prefix(prefix).is_some_and(|digits| {
            !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
        })
    })
}

/// Removes the `refs/heads/` prefix from a branch reference.
pub fn branch_name(reference: &str) -> String {
    reference
        .strip_prefix("refs/heads/")
        .unwrap_or(reference)
        .to_owned()
}

/// The pipeline status of a pull request: a failure wins, then running, then passed.
pub fn summary_status(statuses: &[PipelineStatus]) -> PipelineStatus {
    if statuses.contains(&PipelineStatus::Failed) {
        PipelineStatus::Failed
    } else if statuses.contains(&PipelineStatus::Running) {
        PipelineStatus::Running
    } else if statuses.contains(&PipelineStatus::Passed) {
        PipelineStatus::Passed
    } else {
        PipelineStatus::Unknown
    }
}

/// The text under an "Acceptance criteria" heading, up to the next heading, trimmed.
pub fn criteria_from_body(body: &str) -> String {
    let mut lines = body.split('\n');
    let found = lines.by_ref().any(is_criteria_heading);
    if !found {
        return String::new();
    }
    let mut captured = Vec::new();
    for line in lines {
        if is_any_heading(line) {
            break;
        }
        captured.push(line);
    }
    captured.join("\n").trim().to_owned()
}

fn heading_text(line: &str) -> &str {
    let trimmed = line.trim_start();
    let without_hashes = trimmed.trim_start_matches('#');
    let hashes = trimmed.len() - without_hashes.len();
    if hashes > 6 {
        return "";
    }
    without_hashes.trim()
}

fn is_criteria_heading(line: &str) -> bool {
    let text = heading_text(line);
    let text = text.strip_suffix(':').unwrap_or(text).trim_end();
    text.eq_ignore_ascii_case("Acceptance criteria")
}

fn is_any_heading(line: &str) -> bool {
    let rest = line.trim_start_matches('#');
    let hashes = line.len() - rest.len();
    (1..=6).contains(&hashes) && rest.starts_with(char::is_whitespace)
}
