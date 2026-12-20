//! Pull request watch state parsing, timing, and merge decisions.

use serde_json::Value;

/// A normalized check in a watched pull request.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WatchCheck {
    pub name: String,
    pub workflow: String,
    pub run_id: String,
    pub link: String,
}

/// The normalized state used by polling and notifications.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatchState {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub phase: String,
    pub head_sha: String,
    pub head_ref: String,
    pub failed: Vec<WatchCheck>,
    pub passed: usize,
    pub pending: usize,
}

/// Parses the JSON emitted by `gh pr view` into watch state.
pub fn parse_watched_pr(raw: &str) -> Option<WatchState> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let number = v.get("number")?.as_u64()?;
    if number == 0 {
        return None;
    }
    let state = str_field(&v, "state");
    let title = str_field(&v, "title");
    let head_sha = str_field(&v, "headRefOid");
    let head_ref = str_field(&v, "headRefName");
    let mut failed = Vec::new();
    let mut passed = 0;
    let mut pending = 0;
    if let Some(checks) = v.get("statusCheckRollup").and_then(Value::as_array) {
        for check in checks {
            let typename = str_field(check, "__typename");
            if typename == "StatusContext" {
                match str_field(check, "state").as_str() {
                    "SUCCESS" => passed += 1,
                    "ERROR" | "FAILURE" => failed.push(check_info(check)),
                    "PENDING" => pending += 1,
                    _ => {}
                }
            } else {
                match str_field(check, "status").as_str() {
                    "QUEUED" | "IN_PROGRESS" => pending += 1,
                    "COMPLETED" => match str_field(check, "conclusion").as_str() {
                        "SUCCESS" => passed += 1,
                        "FAILURE" | "TIMED_OUT" | "ACTION_REQUIRED" | "STARTUP_FAILURE" => {
                            failed.push(check_info(check))
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
    }
    let phase = if state == "MERGED" {
        "merged"
    } else if state == "CLOSED" {
        "closed"
    } else if v.get("isDraft").and_then(Value::as_bool) == Some(true) {
        "draft"
    } else if str_field(&v, "mergeStateStatus") == "DIRTY" {
        "conflicts"
    } else if !failed.is_empty() {
        "failed"
    } else if pending > 0 {
        "running"
    } else if str_field(&v, "mergeStateStatus") == "BLOCKED"
        || str_field(&v, "reviewDecision") == "REVIEW_REQUIRED"
        || str_field(&v, "reviewDecision") == "CHANGES_REQUESTED"
    {
        "waiting"
    } else {
        "ready"
    }
    .to_owned();
    Some(WatchState {
        number,
        title,
        state,
        phase,
        head_sha,
        head_ref,
        failed,
        passed,
        pending,
    })
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_owned()
}
fn check_info(v: &Value) -> WatchCheck {
    let link = str_field(v, "detailsUrl");
    let run_id = link
        .split("/runs/")
        .nth(1)
        .and_then(|s| s.split('/').next())
        .unwrap_or("")
        .to_owned();
    WatchCheck {
        name: str_field(v, "name").or_else_empty(str_field(v, "context")),
        workflow: str_field(v, "workflowName"),
        run_id,
        link,
    }
}
trait EmptyFallback {
    fn or_else_empty(self, fallback: String) -> String;
}
impl EmptyFallback for String {
    fn or_else_empty(self, fallback: String) -> String {
        if self.is_empty() {
            fallback
        } else {
            self
        }
    }
}

/// Returns the polling delay, including hidden-window and failure backoff.
pub fn poll_delay_ms(visible: bool, failures: u32) -> u64 {
    let base = if visible { 60_000_u64 } else { 300_000_u64 };
    if failures == 0 {
        base
    } else {
        base.saturating_mul(2_u64.saturating_pow(failures.min(4)))
            .min(600_000)
    }
}

/// Whether merge-when-green should try the current PR state.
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

/// Whether an enabled project should tidy a merged or closed pull request.
pub fn should_tidy(enabled: bool, state: &WatchState) -> bool {
    enabled && matches!(state.phase.as_str(), "merged" | "closed")
}

/// Converts a provider pipeline status to a watch phase.
pub fn provider_phase(status: &str) -> &str {
    match status {
        "failed" => "failed",
        "running" => "running",
        "passed" => "ready",
        _ => "running",
    }
}
