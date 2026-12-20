//! Pull request data from gh and the rules that turn it into tab text, agent prompts and merge copy.

use crate::pr::{base_problem, body_problem, is_commit_sha, is_pr_number, title_problem};
use serde_json::Value;

/// Why the pull request tab cannot show a pull request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrUnavailable {
    GhMissing,
    SignedOut,
    NoRemote,
    NotRepo,
    Detached,
}

/// The tab's sentence for an unavailable state.
pub fn unavailable_text(reason: PrUnavailable) -> &'static str {
    match reason {
        PrUnavailable::GhMissing => "The GitHub CLI (gh) is not installed. Install it from cli.github.com, then reopen this tab.",
        PrUnavailable::SignedOut => "The GitHub CLI is signed out. Run \"gh auth login\" in a terminal, then reopen this tab.",
        PrUnavailable::NoRemote => "This repository has no remote, so there is nowhere to open a pull request. Add one with \"git remote add origin <url>\".",
        PrUnavailable::NotRepo => "This folder is not a git repository.",
        PrUnavailable::Detached => "HEAD is detached. Switch to a branch to open or follow a pull request.",
    }
}

/// What a failed gh call means, from its message.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GhProblem {
    NoPr,
    SignedOut,
    NotRepo,
    NoRemote,
}

/// A pull request as shown on the tab.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrInfo {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub state: String,
    pub is_draft: bool,
    pub base: String,
    pub head: String,
    pub head_sha: String,
    pub mergeable: String,
    pub review_decision: String,
}

/// A check on the tab. Bucket is one of pass, fail, pending, skipping or cancel.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrCheck {
    pub name: String,
    pub workflow: String,
    pub bucket: String,
    pub link: String,
}

/// A review comment or review summary. Path and line are empty for a summary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrComment {
    pub id: i64,
    pub author: String,
    pub body: String,
    pub path: Option<String>,
    pub line: Option<u64>,
    pub url: String,
    pub outdated: bool,
}

/// How to merge a pull request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

impl MergeMethod {
    /// Parses the method name the UI sends.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "squash" => Some(Self::Squash),
            "merge" => Some(Self::Merge),
            "rebase" => Some(Self::Rebase),
            _ => None,
        }
    }

    /// The gh flag name for this method.
    pub fn flag(self) -> &'static str {
        match self {
            Self::Squash => "squash",
            Self::Merge => "merge",
            Self::Rebase => "rebase",
        }
    }
}

/// Why a request is refused before gh runs, or None when it is well formed.
pub fn request_problem_merge(number: u64, head_sha: &str) -> Option<&'static str> {
    if !is_pr_number(number) {
        Some("That is not a pull request number.")
    } else if !is_commit_sha(head_sha) {
        Some("The pull request has not been read yet.")
    } else {
        None
    }
}

/// Why a create request is refused before gh runs, or None when it is well formed.
pub fn request_problem_create(title: &str, body: &str, base: &str) -> Option<&'static str> {
    title_problem(title)
        .or_else(|| body_problem(body))
        .or_else(|| base_problem(base))
}

/// What a failed gh call means for the tab, from its message. None for any other failure.
pub fn classify_gh_failure(message: &str) -> Option<GhProblem> {
    let lower = message.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|needle| lower.contains(needle));
    if has(&["no pull requests found", "could not find any pull requests"]) {
        Some(GhProblem::NoPr)
    } else if has(&[
        "gh auth login",
        "not logged in",
        "no oauth token",
        "authentication required",
        "bad credentials",
        "http 401",
    ]) {
        Some(GhProblem::SignedOut)
    } else if has(&["not a git repository"]) {
        Some(GhProblem::NotRepo)
    } else if has(&["none of the git remotes", "no git remotes", "no remote"]) {
        Some(GhProblem::NoRemote)
    } else {
        None
    }
}

fn text(value: Option<&Value>, fallback: &str) -> String {
    value
        .and_then(Value::as_str)
        .map_or_else(|| fallback.to_owned(), str::to_owned)
}

fn parse_json(raw: &str) -> Option<Value> {
    serde_json::from_str(raw).ok()
}

/// Reads `gh pr view --json` output into a pull request, or None when it is not one.
pub fn parse_pr_info(raw: &str) -> Option<PrInfo> {
    let data = parse_json(raw)?;
    let number = data.get("number")?.as_u64().filter(|n| is_pr_number(*n))?;
    let state = text(data.get("state"), "");
    let mergeable = text(data.get("mergeable"), "");
    Some(PrInfo {
        number,
        title: text(data.get("title"), ""),
        url: text(data.get("url"), ""),
        state: if state == "MERGED" || state == "CLOSED" {
            state
        } else {
            "OPEN".into()
        },
        is_draft: data.get("isDraft").and_then(Value::as_bool) == Some(true),
        base: text(data.get("baseRefName"), ""),
        head: text(data.get("headRefName"), ""),
        head_sha: text(data.get("headRefOid"), ""),
        mergeable: if mergeable == "MERGEABLE" || mergeable == "CONFLICTING" {
            mergeable
        } else {
            "UNKNOWN".into()
        },
        review_decision: text(data.get("reviewDecision"), ""),
    })
}

/// Reads `gh pr checks --json` output. Unnamed checks are dropped; an unknown bucket becomes pending.
pub fn parse_checks(raw: &str) -> Vec<PrCheck> {
    let Some(items) = parse_json(raw) else {
        return Vec::new();
    };
    let Some(items) = items.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| (text(item.get("name"), ""), item))
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, item)| {
            let bucket = text(item.get("bucket"), "");
            let known = ["pass", "fail", "pending", "skipping", "cancel"];
            PrCheck {
                name,
                workflow: text(item.get("workflow"), ""),
                bucket: if known.contains(&bucket.as_str()) {
                    bucket
                } else {
                    "pending".into()
                },
                link: text(item.get("link"), ""),
            }
        })
        .collect()
}

/// Reads the line comments of `gh api repos/.../pulls/N/comments` output.
pub fn parse_review_comments(raw: &str) -> Vec<PrComment> {
    let Some(items) = parse_json(raw) else {
        return Vec::new();
    };
    let Some(items) = items.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter(|item| {
            item.get("id").is_some_and(Value::is_i64) && !text(item.get("body"), "").is_empty()
        })
        .map(|item| {
            let line = item
                .get("line")
                .and_then(Value::as_u64)
                .or_else(|| item.get("original_line").and_then(Value::as_u64));
            let path = text(item.get("path"), "");
            PrComment {
                id: item.get("id").and_then(Value::as_i64).unwrap_or(0),
                author: item
                    .get("user")
                    .and_then(|user| user.get("login"))
                    .and_then(Value::as_str)
                    .unwrap_or("someone")
                    .to_owned(),
                body: text(item.get("body"), ""),
                path: (!path.is_empty()).then_some(path),
                line,
                url: text(item.get("html_url"), ""),
                outdated: item.get("line").is_none_or(Value::is_null),
            }
        })
        .collect()
}

/// Reads the review summaries of `gh pr view --json reviews` that carry a body.
pub fn parse_review_summaries(raw: &str) -> Vec<PrComment> {
    let Some(data) = parse_json(raw) else {
        return Vec::new();
    };
    let reviews = data
        .get("reviews")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    reviews
        .iter()
        .filter(|review| !text(review.get("body"), "").trim().is_empty())
        .enumerate()
        .map(|(index, review)| PrComment {
            id: -(i64::try_from(index).unwrap_or(0) + 1),
            author: review
                .get("author")
                .and_then(|author| author.get("login"))
                .and_then(Value::as_str)
                .unwrap_or("someone")
                .to_owned(),
            body: text(review.get("body"), ""),
            path: None,
            line: None,
            url: String::new(),
            outdated: false,
        })
        .collect()
}

/// The checks that failed.
pub fn failed_checks(checks: &[PrCheck]) -> Vec<PrCheck> {
    checks
        .iter()
        .filter(|check| check.bucket == "fail")
        .cloned()
        .collect()
}

const FEEDBACK_MAX: usize = 40;
const BODY_MAX: usize = 600;

/// Collapses whitespace and cuts to `max` characters with "...".
pub fn one_line(value: &str, max: usize) -> String {
    let flat = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > max {
        let head: String = flat.chars().take(max).collect();
        format!("{head}...")
    } else {
        flat
    }
}

/// One review comment as a prompt line.
pub fn comment_line(comment: &PrComment) -> String {
    let place = match &comment.path {
        Some(path) => match comment.line.filter(|line| *line > 0) {
            Some(line) => format!("@{path}#L{line} "),
            None => format!("@{path} "),
        },
        None => String::new(),
    };
    let stale = if comment.outdated && comment.path.is_some() {
        " (on an older version of the code)"
    } else {
        ""
    };
    format!(
        "{place}{}: {}{stale}",
        comment.author,
        one_line(&comment.body, BODY_MAX)
    )
}

/// One failed check as a prompt line.
pub fn check_line(check: &PrCheck) -> String {
    let name = if check.workflow.is_empty() {
        check.name.clone()
    } else {
        format!("{} / {}", check.workflow, check.name)
    };
    if check.link.is_empty() {
        name
    } else {
        format!("{name} ({})", check.link)
    }
}

/// The prompt for an agent: what reviewers asked for and what CI rejected.
pub fn feedback_message(
    number: u64,
    title: &str,
    comments: &[PrComment],
    failures: &[PrCheck],
) -> String {
    let mut parts = vec![format!(
        "Address the feedback on pull request #{number} ({}).",
        one_line(title, 120)
    )];
    if !comments.is_empty() {
        let shown: Vec<String> = comments
            .iter()
            .take(FEEDBACK_MAX)
            .map(|comment| format!("- {}", comment_line(comment)))
            .collect();
        let more = comments.len().saturating_sub(FEEDBACK_MAX);
        let tail = if more > 0 {
            format!("\n(and {more} more)")
        } else {
            String::new()
        };
        parts.push(format!("Review comments:\n{}{tail}", shown.join("\n")));
    }
    if !failures.is_empty() {
        let shown: Vec<String> = failures
            .iter()
            .take(FEEDBACK_MAX)
            .map(|check| format!("- {}", check_line(check)))
            .collect();
        parts.push(format!("CI failures:\n{}", shown.join("\n")));
    }
    format!("{} ", parts.join("\n\n"))
}

/// The confirmation copy for a merge.
pub struct MergeCopy {
    pub title: String,
    pub body: String,
    pub confirm_label: String,
}

/// The confirmation text for a merge, naming the pull request on the message and the button.
pub fn merge_copy(number: u64, title: &str, base: &str, method: MergeMethod) -> MergeCopy {
    let how = match method {
        MergeMethod::Squash => "squash and merge",
        MergeMethod::Rebase => "rebase and merge",
        MergeMethod::Merge => "merge",
    };
    let name = format!("#{number} {}", one_line(title, 80));
    MergeCopy {
        title: "Merge this pull request?".into(),
        body: format!("This will {how} {name} into {base}. Merging cannot be undone from Dawsha."),
        confirm_label: format!("Merge {name}"),
    }
}
