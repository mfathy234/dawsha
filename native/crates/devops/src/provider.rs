//! The provider interface shared by GitHub and Azure DevOps, its error type, and the helpers both providers use.

use crate::model::{
    AccountState, AccountStatus, BoardScope, Deployment, LineAnchor, LineComment, Pipeline,
    ProviderKind, PullRequest, PullRequestDetail, ReviewThread, ReviewVote, WorkItem,
};
use std::fmt;

/// A failure a user can read. The message never contains a token.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DevopsError {
    pub state: AccountState,
    pub message: String,
}

impl DevopsError {
    /// A failure in the given account state with a user-readable message.
    pub fn new(state: AccountState, message: impl Into<String>) -> Self {
        Self {
            state,
            message: message.into(),
        }
    }

    /// A generic failure of the request itself.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(AccountState::Unavailable, message)
    }
}

impl fmt::Display for DevopsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for DevopsError {}

/// The sentence shown in place of a section that could not be read.
pub fn unavailable_note(error: &DevopsError, section: &str, permission: &str) -> String {
    if error.state == AccountState::MissingPermission {
        format!("{section} unavailable. Missing {permission} permission.")
    } else {
        format!("{section} unavailable. Check Connected accounts and try again.")
    }
}

/// Percent-encodes a value the way encodeURIComponent does, so reserved characters inside a segment or query value survive.
pub fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// What the Dawsha windows need from a GitHub or Azure DevOps repository.
pub trait DevopsProvider {
    /// Which service this provider talks to.
    fn kind(&self) -> ProviderKind;
    /// Whether the account works, with the hint for fixing it when it does not.
    fn status(&self) -> AccountStatus;
    /// The open pull requests I authored or was asked to review.
    fn list_my_pull_requests(&self) -> Result<Vec<PullRequest>, DevopsError>;
    /// The same pull requests as soon as possible; a provider that needs a call per pull request leaves those out.
    fn list_open_pull_requests(&self) -> Result<Vec<PullRequest>, DevopsError> {
        self.list_my_pull_requests()
    }
    /// Fills in what [`Self::list_open_pull_requests`] left out.
    fn add_pull_request_details(&self, pull: PullRequest) -> PullRequest {
        pull
    }
    /// The open pull request for a branch, if there is one.
    fn find_branch(&self, branch: &str) -> Result<Option<PullRequest>, DevopsError>;
    /// One pull request with its files (when asked), threads and pipelines.
    fn get_pull_request(
        &self,
        id: u64,
        include_files: bool,
    ) -> Result<PullRequestDetail, DevopsError>;
    /// Every review thread on a pull request.
    fn list_threads(&self, id: u64) -> Result<Vec<ReviewThread>, DevopsError>;
    /// One review thread, or None when it is gone.
    fn get_thread(&self, id: u64, thread: &str) -> Result<Option<ReviewThread>, DevopsError>;
    /// Replies in a thread. `validated` is the thread the caller already read, when it has one.
    fn reply_to_thread(
        &self,
        id: u64,
        thread: &str,
        text: &str,
        validated: Option<&ReviewThread>,
    ) -> Result<(), DevopsError>;
    /// Starts a thread: on a line when an anchor is given, else at the pull request level.
    fn create_thread(
        &self,
        id: u64,
        anchor: Option<&LineAnchor>,
        text: &str,
    ) -> Result<(), DevopsError>;
    /// Marks a thread resolved.
    fn resolve_thread(&self, id: u64, thread: &str) -> Result<(), DevopsError>;
    /// Submits a review with its vote, overall text and line comments. `head_sha` guards against a moved PR.
    fn submit_review(
        &self,
        id: u64,
        vote: ReviewVote,
        text: &str,
        comments: &[LineComment],
        head_sha: Option<&str>,
    ) -> Result<(), DevopsError>;
    /// The builds, workflow runs and checks of a pull request.
    fn list_pipelines_for_pr(&self, id: u64) -> Result<Vec<Pipeline>, DevopsError>;
    /// Runs one pipeline again.
    fn rerun_pipeline(&self, id: u64, pipeline: &str) -> Result<(), DevopsError>;
    /// The work items assigned to me in the current iteration.
    fn my_work_items(&self) -> Result<Vec<WorkItem>, DevopsError>;
    /// Everyone's open work items, without descriptions, for the board to filter.
    fn board_work_items(&self, scope: BoardScope) -> Result<Vec<WorkItem>, DevopsError>;
    /// One work item with its description and criteria.
    fn get_work_item(&self, id: u64) -> Result<WorkItem, DevopsError>;
    /// The latest result per environment.
    fn deployments(&self) -> Result<Vec<Deployment>, DevopsError>;
}

/// Whether an account state is one the settings page explains with a command or a token prompt.
pub fn is_sign_in_state(state: AccountState) -> bool {
    matches!(state, AccountState::SignedOut | AccountState::CliMissing)
}
