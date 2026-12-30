//! Pull request watch state: parsing gh output, phases, polling delays, and the merge, tidy and fix decisions.

use serde_json::Value;

/// The most failed checks kept on a state.
pub const FAILED_MAX: usize = 12;
/// Branches that are never a session's own pull request.
pub const DEFAULT_BRANCHES: [&str; 5] = ["main", "master", "develop", "trunk", "HEAD"];
const POLL_VISIBLE_MS: u64 = 60_000;
const POLL_HIDDEN_MS: u64 = 300_000;
const BACKOFF_MAX_MS: u64 = 600_000;

/// The outcome of one check in a pull request's rollup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bucket {
    Pass,
    Fail,
    Pending,
    Skipping,
}

/// A normalized check in a watched pull request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatchCheck {
    pub name: String,
    pub workflow: String,
    pub bucket: Bucket,
    pub link: String,
    /// The GitHub Actions run id, when the check belongs to one.
    pub run_id: String,
}

/// The normalized state used by polling, the status line and notifications.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatchState {
    pub provider: Option<String>,
    pub pipeline: Option<String>,
    pub number: u64,
    pub title: String,
    pub url: String,
    /// GitHub's completion time when the pull request ended.
    pub closed_at: Option<String>,
    pub state: String,
    pub is_draft: bool,
    pub head_sha: String,
    pub head_ref: String,
    pub base_ref: String,
    pub merge_state: String,
    pub review_decision: String,
    pub phase: String,
    pub failed: Vec<WatchCheck>,
    pub failed_count: usize,
    pub pending: usize,
    pub passed: usize,
}

/// What a delivery host (Azure DevOps) reports about a pull request, before it becomes a watch state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeliveryPr {
    pub provider: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub head_sha: String,
    pub branch: String,
    pub target: String,
    pub pipeline: String,
    pub changes_requested: bool,
}

fn text(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).unwrap_or("").to_owned()
}

fn upper(value: Option<&Value>) -> String {
    text(value).to_uppercase()
}

fn is_pr_number(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .filter(|number| *number > 0 && *number < 1_000_000_000)
}

/// The run id in a GitHub Actions details link, or an empty string.
pub fn run_id_of(link: &str) -> String {
    link.split("/actions/runs/")
        .nth(1)
        .map(|rest| rest.chars().take_while(|c| c.is_ascii_digit()).collect())
        .unwrap_or_default()
}

fn bucket_of(item: &Value) -> Bucket {
    let is_status = item.get("__typename").and_then(Value::as_str) == Some("StatusContext")
        || (item.get("context").is_some_and(Value::is_string) && item.get("status").is_none());
    if is_status {
        return match upper(item.get("state")).as_str() {
            "SUCCESS" => Bucket::Pass,
            "FAILURE" | "ERROR" => Bucket::Fail,
            _ => Bucket::Pending,
        };
    }
    if upper(item.get("status")) != "COMPLETED" {
        return Bucket::Pending;
    }
    match upper(item.get("conclusion")).as_str() {
        "SUCCESS" => Bucket::Pass,
        "SKIPPED" | "NEUTRAL" => Bucket::Skipping,
        _ => Bucket::Fail,
    }
}

/// Reads the `statusCheckRollup` array of `gh pr view --json`, dropping unnamed entries.
pub fn parse_rollup(value: Option<&Value>) -> Vec<WatchCheck> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let link = match text(item.get("detailsUrl")) {
                link if link.is_empty() => text(item.get("targetUrl")),
                link => link,
            };
            let name = match text(item.get("name")) {
                name if name.is_empty() => text(item.get("context")),
                name => name,
            };
            (!name.is_empty()).then(|| WatchCheck {
                name,
                workflow: text(item.get("workflowName")),
                bucket: bucket_of(item),
                run_id: run_id_of(&link),
                link,
            })
        })
        .collect()
}

/// The phase of a pull request from its state, draft flag, merge state and checks.
pub fn pr_phase(
    state: &str,
    is_draft: bool,
    merge_state: &str,
    failed: usize,
    pending: usize,
) -> &'static str {
    if state == "MERGED" {
        "merged"
    } else if state == "CLOSED" {
        "closed"
    } else if failed > 0 {
        "failed"
    } else if pending > 0 {
        "running"
    } else if is_draft || merge_state == "DRAFT" {
        "draft"
    } else if merge_state == "DIRTY" {
        "conflicts"
    } else if merge_state == "CLEAN" || merge_state == "HAS_HOOKS" {
        "ready"
    } else {
        "waiting"
    }
}

/// The state of a pull request from `gh pr view --json` output, or None when it is not a pull request.
pub fn parse_watched_pr(raw: &str) -> Option<WatchState> {
    let data: Value = serde_json::from_str(raw).ok()?;
    let number = is_pr_number(data.get("number")?)?;
    let raw_state = upper(data.get("state"));
    let state = if raw_state == "MERGED" || raw_state == "CLOSED" {
        raw_state
    } else {
        "OPEN".to_owned()
    };
    let checks = parse_rollup(data.get("statusCheckRollup"));
    let failed: Vec<WatchCheck> = checks
        .iter()
        .filter(|check| check.bucket == Bucket::Fail)
        .cloned()
        .collect();
    let pending = checks
        .iter()
        .filter(|check| check.bucket == Bucket::Pending)
        .count();
    let is_draft = data.get("isDraft").and_then(Value::as_bool) == Some(true);
    let merge_state = upper(data.get("mergeStateStatus"));
    let phase = pr_phase(&state, is_draft, &merge_state, failed.len(), pending);
    Some(WatchState {
        provider: None,
        pipeline: None,
        number,
        title: text(data.get("title")),
        url: text(data.get("url")),
        closed_at: data
            .get("closedAt")
            .and_then(Value::as_str)
            .map(str::to_owned),
        state,
        is_draft,
        head_sha: text(data.get("headRefOid")),
        head_ref: text(data.get("headRefName")),
        base_ref: text(data.get("baseRefName")),
        merge_state,
        review_decision: upper(data.get("reviewDecision")),
        phase: phase.to_owned(),
        failed_count: failed.len(),
        failed: failed.into_iter().take(FAILED_MAX).collect(),
        pending,
        passed: checks.len() - checks.iter().filter(|c| c.bucket == Bucket::Fail).count() - pending,
    })
}

/// The watch state for an Azure DevOps pull request, from what the provider reports.
pub fn delivery_state(input: &DeliveryPr) -> WatchState {
    let failed_count = usize::from(input.pipeline == "failed");
    let pending = usize::from(input.pipeline == "running");
    let phase = match input.pipeline.as_str() {
        "failed" => "failed",
        "running" => "running",
        _ => "waiting",
    };
    WatchState {
        provider: Some(input.provider.clone()),
        pipeline: Some(input.pipeline.clone()),
        number: input.number,
        title: input.title.clone(),
        url: input.url.clone(),
        closed_at: None,
        state: "OPEN".into(),
        is_draft: false,
        head_sha: input.head_sha.clone(),
        head_ref: input.branch.clone(),
        base_ref: input.target.clone(),
        merge_state: String::new(),
        review_decision: if input.changes_requested {
            "CHANGES_REQUESTED".into()
        } else {
            String::new()
        },
        phase: phase.into(),
        failed: Vec::new(),
        failed_count,
        pending,
        passed: usize::from(input.pipeline == "passed"),
    }
}

/// The polling delay in milliseconds: 60 s visible, 5 min hidden, doubling after failures up to 10 min.
pub fn poll_delay_ms(visible: bool, failures: u32) -> u64 {
    let base = if visible {
        POLL_VISIBLE_MS
    } else {
        POLL_HIDDEN_MS
    };
    base.saturating_mul(2_u64.saturating_pow(failures.min(4)))
        .min(BACKOFF_MAX_MS)
}

/// Merge when green: every check passed and GitHub calls it mergeable. A blocked review only counts with --admin.
pub fn should_merge(
    enabled: bool,
    state: &WatchState,
    admin: bool,
    last_tried_sha: Option<&str>,
) -> bool {
    enabled
        && state.state == "OPEN"
        && !state.head_sha.is_empty()
        && Some(state.head_sha.as_str()) != last_tried_sha
        && (state.phase == "ready" || (state.phase == "waiting" && admin))
}

/// Tidy up after a merge or close, when the project asked for it.
pub fn should_tidy(enabled: bool, state: &WatchState) -> bool {
    enabled && matches!(state.phase.as_str(), "merged" | "closed")
}

/// Fix CI automatically once per failing commit, after the other checks have finished.
pub fn should_auto_fix(enabled: bool, state: &WatchState, last_fixed_sha: Option<&str>) -> bool {
    enabled
        && state.phase == "failed"
        && state.pending == 0
        && state.failed_count > 0
        && !state.head_sha.is_empty()
        && Some(state.head_sha.as_str()) != last_fixed_sha
}

/// A pull request seen as already merged (never open in this run) only counts when the checkout is exactly on its last commit.
pub fn tidy_is_strict(seen_open: bool) -> bool {
    !seen_open
}

/// Whether a branch is worth looking up for a pull request.
pub fn worth_looking(branch: Option<&str>) -> bool {
    matches!(branch, Some(name) if !DEFAULT_BRANCHES.contains(&name))
}

/// How long a session waits before looking for its pull request again after gh says it is unavailable.
pub const UNAVAILABLE_MS: u64 = 1_800_000;
/// How long to wait before the next look for a branch that has no pull request yet.
pub const DISCOVER_MS: u64 = 300_000;

/// The pipeline status of a watch state: the provider's value, else derived from its checks.
pub fn pipeline_of(state: &WatchState) -> &'static str {
    if let Some(pipeline) = state.pipeline.as_deref() {
        return match pipeline {
            "failed" => "failed",
            "running" => "running",
            "passed" => "passed",
            _ => "unknown",
        };
    }
    if state.failed_count > 0 {
        "failed"
    } else if state.pending > 0 {
        "running"
    } else if state.passed > 0 {
        "passed"
    } else {
        "unknown"
    }
}
