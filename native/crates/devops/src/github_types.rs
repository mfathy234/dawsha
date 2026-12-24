//! GitHub wire types: the GraphQL and REST shapes the provider reads, and the status and date helpers beside them.

use crate::model::PipelineStatus;
use serde::Deserialize;
use serde_json::Value;

/// A GraphQL or REST connection: its nodes, the cursor for the next page, and the total when the query asks for one.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection<T> {
    #[serde(default = "Vec::new")]
    pub nodes: Vec<T>,
    pub page_info: Option<PageInfo>,
    pub total_count: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub has_next_page: bool,
    pub end_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Login {
    pub login: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Requester {
    pub login: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestNode {
    pub requested_reviewer: Option<Requester>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestReview {
    pub author: Option<Login>,
    pub state: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentNode {
    pub author: Option<Login>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSummary {
    pub comments: Connection<CommentNode>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewNode {
    pub body: String,
    pub state: String,
    pub author: Option<Login>,
    pub submitted_at: String,
}

#[derive(Debug, Deserialize)]
pub struct StatusRollup {
    pub state: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitInfo {
    pub status_check_rollup: Option<StatusRollup>,
}

#[derive(Debug, Deserialize)]
pub struct CommitNode {
    pub commit: CommitInfo,
}

#[derive(Debug, Deserialize)]
pub struct IssueRef {
    pub number: u64,
}

/// The pull request fields the GraphQL queries ask for.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPr {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub body: Option<String>,
    pub author: Option<Login>,
    pub head_ref_name: String,
    pub base_ref_name: String,
    pub head_ref_oid: String,
    pub review_requests: Option<Connection<RequestNode>>,
    pub latest_reviews: Option<Connection<LatestReview>>,
    pub comments: Option<Connection<CommentNode>>,
    pub review_threads: Option<Connection<ThreadSummary>>,
    pub reviews: Option<Connection<ReviewNode>>,
    pub commits: Option<Connection<CommitNode>>,
    pub closing_issues_references: Option<Connection<IssueRef>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GraphError {
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GraphReply<T> {
    pub data: Option<T>,
    #[serde(default)]
    pub errors: Vec<GraphError>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RepositoryData<T> {
    pub repository: T,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullsData {
    pub pull_requests: Connection<GhPr>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullData {
    pub pull_request: GhPr,
}

#[derive(Debug, Deserialize)]
pub struct FileEntry {
    pub filename: String,
    pub patch: Option<String>,
}

/// GitHub's status words, mapped to the pipeline status the lists show.
pub fn github_status(value: Option<&str>) -> PipelineStatus {
    match value.unwrap_or("") {
        "FAILURE" | "ERROR" | "failure" | "timed_out" | "action_required" | "startup_failure" => {
            PipelineStatus::Failed
        }
        "SUCCESS" | "success" => PipelineStatus::Passed,
        "PENDING" | "EXPECTED" | "queued" | "in_progress" | "waiting" | "requested" | "pending" => {
            PipelineStatus::Running
        }
        _ => PipelineStatus::Unknown,
    }
}

/// The pull request fields every query selects, in one GraphQL fragment.
pub const PR_FIELDS: &str = "number title url body author { login } headRefName baseRefName headRefOid
  reviewRequests(first: 50) { nodes { requestedReviewer { ... on User { login } ... on Team { name } } } }
  latestReviews(first: 50) { nodes { author { login } state } }
  comments(last: 1) { totalCount nodes { author { login } createdAt } }
  reviewThreads(first: 30) { totalCount nodes { comments(last:20) { totalCount nodes { author { login } createdAt } } } }
  reviews(last: 30) { nodes { body state author { login } submittedAt } }
  commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }
  closingIssuesReferences(first: 10) { nodes { number } }";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GhComment {
    pub database_id: u64,
    pub author: Option<Login>,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GhThread {
    pub id: String,
    pub line: Option<u64>,
    pub original_line: Option<u64>,
    pub path: String,
    pub diff_side: String,
    pub is_resolved: bool,
    pub comments: Connection<GhComment>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ThreadsOf {
    pub review_threads: Connection<GhThread>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ThreadsPull {
    pub pull_request: ThreadsOf,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HeadedPull {
    pub id: String,
    pub head_ref_oid: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct HeadedPullData {
    #[serde(rename = "pullRequest")]
    pub pull_request: HeadedPull,
}

#[derive(Debug, Deserialize)]
pub(crate) struct HeadRef {
    pub head: Head,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Head {
    pub sha: String,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct RunsReply {
    #[serde(default)]
    pub workflow_runs: Vec<RunNode>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RunNode {
    pub id: u64,
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct ChecksReply {
    #[serde(default)]
    pub check_runs: Vec<CheckNode>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CheckNode {
    pub id: u64,
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub details_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RestComment {
    pub id: u64,
    pub user: Option<Login>,
    pub body: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RestReview {
    pub id: u64,
    pub user: Option<Login>,
    pub body: Option<String>,
    pub submitted_at: String,
    pub state: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GhIssue {
    pub number: u64,
    pub title: String,
    pub body: Option<String>,
    pub state: String,
    pub html_url: Option<String>,
    pub pull_request: Option<Value>,
    #[serde(default)]
    pub assignees: Vec<Login>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct IterationValue {
    pub title: Option<String>,
    #[serde(rename = "startDate")]
    pub start_date: Option<String>,
    pub duration: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectItem {
    pub field_values: Connection<IterationValue>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IssueProjects {
    pub project_items: Connection<ProjectItem>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct IssueRepo {
    pub issue: IssueProjects,
}

#[derive(Debug, Deserialize)]
pub(crate) struct DeployRecord {
    pub id: u64,
    pub environment: String,
    #[serde(rename = "ref")]
    pub git_ref: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct DeployState {
    pub state: String,
}

pub(crate) const DAY_MS: i64 = 86_400_000;

pub(crate) fn covers(value: &IterationValue, now: i64) -> bool {
    let Some(start) = value.start_date.as_deref().and_then(parse_day_ms) else {
        return false;
    };
    let length = i64::try_from(value.duration.unwrap_or(0)).unwrap_or(0) * DAY_MS;
    start <= now && now < start + length
}

/// The milliseconds since the epoch at the start of a `YYYY-MM-DD` day, read as UTC.
pub(crate) fn parse_day_ms(text: &str) -> Option<i64> {
    let day = text.get(0..10)?;
    let mut parts = day.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let date: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&date) {
        return None;
    }
    Some(days_from_civil(year, month, date) * DAY_MS)
}

pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let year_of_era = y - era * 400;
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}
