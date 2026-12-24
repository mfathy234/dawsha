//! Azure DevOps wire types: the REST shapes the provider reads, and the failure and scope types the transport uses.

use serde::Deserialize;
use serde_json::Value;

use crate::provider::DevopsError;

/// A person as Azure DevOps names them.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    #[serde(default)]
    pub id: String,
    pub display_name: Option<String>,
    pub provider_display_name: Option<String>,
}

/// The `value` array of a list response.
#[derive(Debug, Deserialize)]
pub struct Page<T> {
    #[serde(default = "Vec::new")]
    pub value: Vec<T>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RepoRef {
    #[serde(default)]
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitRef {
    pub commit_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkSource {
    pub repository: Option<RepoRef>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AzureReviewer {
    #[serde(default)]
    pub id: String,
    pub display_name: Option<String>,
    #[serde(default)]
    pub vote: i64,
}

/// A pull request as the REST API returns it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AzurePr {
    pub pull_request_id: u64,
    pub title: String,
    pub description: Option<String>,
    pub source_ref_name: String,
    pub target_ref_name: String,
    pub created_by: Identity,
    #[serde(default)]
    pub reviewers: Vec<AzureReviewer>,
    pub last_merge_source_commit: Option<CommitRef>,
    pub last_merge_target_commit: Option<CommitRef>,
    pub fork_source: Option<ForkSource>,
    pub status: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct AuthorRef {
    pub display_name: Option<String>,
    pub provider_display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AzureComment {
    pub id: u64,
    #[serde(default)]
    pub author: Option<AuthorRef>,
    pub content: Option<String>,
    pub published_date: String,
    #[serde(default)]
    pub is_deleted: bool,
    pub comment_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Position {
    pub line: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadContext {
    pub file_path: Option<String>,
    pub right_file_start: Option<Position>,
    pub left_file_start: Option<Position>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AzureThread {
    pub id: u64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub is_deleted: bool,
    #[serde(default)]
    pub comments: Vec<AzureComment>,
    pub thread_context: Option<ThreadContext>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    pub id: u64,
    #[serde(default)]
    pub definition: BuildDefinitionRef,
    #[serde(default)]
    pub build_number: String,
    #[serde(default)]
    pub status: String,
    pub result: Option<String>,
    #[serde(default)]
    pub source_branch: String,
    #[serde(default)]
    pub source_version: String,
    pub repository: Option<RepoRef>,
    pub template_parameters: Option<Value>,
    pub parameters: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct BuildDefinitionRef {
    pub id: u64,
    #[serde(default)]
    pub name: String,
}

/// A failed request: either a DevopsError, or a response too large to read.
#[derive(Debug)]
pub(crate) enum FetchError {
    Failed(DevopsError),
    TooLarge,
}

impl FetchError {
    pub(crate) fn into_devops(self) -> DevopsError {
        match self {
            FetchError::Failed(error) => error,
            FetchError::TooLarge => {
                DevopsError::unavailable("Azure DevOps could not complete the request.")
            }
        }
    }
}

/// Whether a request goes to the project or to the organization.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Scope {
    Project,
    Organization,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectionData {
    pub authenticated_user: Identity,
}
