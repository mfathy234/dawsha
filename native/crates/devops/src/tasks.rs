//! Pull request tasks: the CI fix prompt from failed logs, and the guarded merge of a watched pull request.

use crate::cli::{GhCredential, Tools, SLOW_MS};
use crate::pr::{is_commit_sha, is_pr_number, parse_merge_command};
use crate::watch::{parse_watched_pr, WatchCheck, FAILED_MAX};
use crate::watch_text::{check_name, fix_ci_message, trim_failed_log_default, FixLog};

const RUN_MAX: usize = 3;
const LOG_MS: u64 = 60_000;
const MESSAGE_MAX: usize = 9_000;
const WATCH_FIELDS: &str = "state,mergeStateStatus,statusCheckRollup,reviewDecision,url,number,title,isDraft,headRefOid,headRefName,baseRefName";

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    let start = lines.len().saturating_sub(3);
    lines[start..].join("\n").chars().take(400).collect()
}

/// The logs of the failed runs behind some failed checks, trimmed, one entry per run. `repo` is `host/owner/repo`;
/// without it gh takes the folder's own.
pub fn failed_logs(
    tools: &Tools<'_>,
    folder: &str,
    failed: &[WatchCheck],
    repo: Option<&str>,
    credential: Option<GhCredential<'_>>,
) -> Vec<FixLog> {
    let mut by_run: Vec<(String, Vec<&WatchCheck>)> = Vec::new();
    let mut loose: Vec<&WatchCheck> = Vec::new();
    for check in failed.iter().take(FAILED_MAX) {
        if check.run_id.is_empty() || !check.run_id.chars().all(|c| c.is_ascii_digit()) {
            loose.push(check);
        } else if let Some(group) = by_run.iter_mut().find(|(id, _)| *id == check.run_id) {
            group.1.push(check);
        } else {
            by_run.push((check.run_id.clone(), vec![check]));
        }
    }
    let mut logs = Vec::new();
    for (run_id, checks) in by_run.iter().take(RUN_MAX) {
        let mut args = vec!["run", "view", run_id.as_str(), "--log-failed"];
        if let Some(repo) = repo {
            args.extend(["-R", repo]);
        }
        let result = tools.gh_with(folder, &args, LOG_MS, credential, None);
        logs.push(FixLog {
            check: checks
                .iter()
                .map(|c| check_name(c))
                .collect::<Vec<_>>()
                .join(", "),
            log: if result.ok {
                trim_failed_log_default(&result.stdout)
            } else {
                String::new()
            },
        });
    }
    logs.extend(loose.iter().map(|check| FixLog {
        check: check_name(check),
        log: String::new(),
    }));
    logs
}

/// The "CI failed on PR #N" prompt for the agent, from the failed checks of a pull request.
pub fn build_fix_message(
    tools: &Tools<'_>,
    folder: &str,
    number: u64,
    failed: &[WatchCheck],
) -> Result<String, String> {
    if !is_pr_number(number) {
        return Err("That is not a pull request number.".into());
    }
    if failed.is_empty() {
        return Err("No check is failing.".into());
    }
    let logs = failed_logs(tools, folder, failed, None, None);
    let message = fix_ci_message(number, &logs);
    if message.chars().count() > MESSAGE_MAX {
        let head: String = message.chars().take(MESSAGE_MAX).collect();
        Ok(format!("{head}...\n\nFix it and push."))
    } else {
        Ok(message)
    }
}

/// Merges a pull request with the project's merge command, after reading it again: it must be open, on the commit the user saw, and ready.
pub fn merge_watched(
    tools: &Tools<'_>,
    folder: &str,
    number: u64,
    head_sha: &str,
    command: &str,
) -> Result<String, String> {
    let (args, admin) = parse_merge_command(command, number, head_sha)?;
    let number_arg = number.to_string();
    let view = tools.gh(
        folder,
        &["pr", "view", &number_arg, "--json", WATCH_FIELDS],
        SLOW_MS,
    );
    let state = if view.ok {
        parse_watched_pr(&view.stdout)
    } else {
        None
    };
    let Some(state) = state.filter(|state| state.number == number) else {
        return Err(if view.ok {
            "Could not read the pull request.".into()
        } else {
            let shown = tail(&view.message);
            if shown.is_empty() {
                "Could not read the pull request.".into()
            } else {
                shown
            }
        });
    };
    if state.state != "OPEN" {
        return Err(format!(
            "PR #{} is already {}.",
            state.number,
            state.state.to_lowercase()
        ));
    }
    if !state.head_sha.eq_ignore_ascii_case(head_sha) || !is_commit_sha(head_sha) {
        return Err(
            "The branch changed since the checks passed. Waiting for the new checks.".into(),
        );
    }
    let ready = state.phase == "ready" || (state.phase == "waiting" && admin);
    if !ready {
        return Err(format!("PR #{} is not ready to merge yet.", state.number));
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let merged = tools.gh(folder, &refs, SLOW_MS);
    if merged.ok {
        Ok(format!("Merged PR #{}.", state.number))
    } else {
        let shown = tail(&merged.message);
        Err(if shown.is_empty() {
            "gh could not merge the pull request.".into()
        } else {
            shown
        })
    }
}
