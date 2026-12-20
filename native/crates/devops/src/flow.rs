//! Pull request overview, create and merge through gh, for a folder that is a known project.

use crate::cli::{Tools, SLOW_MS};
use crate::prflow::{
    classify_gh_failure, parse_checks, parse_pr_info, parse_review_comments,
    parse_review_summaries, request_problem_create, request_problem_merge, unavailable_text,
    GhProblem, MergeMethod, PrCheck, PrComment, PrInfo, PrUnavailable,
};

const PR_FIELDS: &str = "number,title,url,state,isDraft,baseRefName,headRefName,headRefOid,mergeable,reviewDecision,reviews";
const QUICK_MS: u64 = 30_000;

/// The overview of a folder's pull request, or why there is none to show.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Overview {
    Ready {
        branch: String,
        remote: String,
        pr: Option<Box<PrInfo>>,
        checks: Vec<PrCheck>,
        comments: Vec<PrComment>,
    },
    Unavailable {
        reason: PrUnavailable,
        message: String,
    },
    Failed {
        message: String,
    },
}

/// A request for the pull request tab.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PrRequest {
    Overview {
        folder: String,
    },
    Create {
        folder: String,
        title: String,
        body: String,
        base: String,
        draft: bool,
    },
    Merge {
        folder: String,
        number: u64,
        head_sha: String,
        method: MergeMethod,
    },
}

/// The result of a create or merge.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ActionResult {
    Done {
        message: String,
        url: Option<String>,
    },
    Refused {
        error: String,
    },
}

struct Repo {
    root: String,
    branch: String,
    remote: String,
}

enum Inspect {
    Repo(Repo),
    Stop(Box<Overview>),
}

/// The last lines of some command output, short enough to show in a tab.
pub fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    let start = lines.len().saturating_sub(4);
    let joined = lines[start..].join("\n");
    joined.chars().take(600).collect()
}

fn or_fallback(message: &str, fallback: &str) -> String {
    let shown = tail(message);
    if shown.is_empty() {
        fallback.to_owned()
    } else {
        shown
    }
}

fn unavailable(reason: PrUnavailable) -> Overview {
    Overview::Unavailable {
        reason,
        message: unavailable_text(reason).to_owned(),
    }
}

fn failed(message: &str) -> Overview {
    Overview::Failed {
        message: or_fallback(message, "gh failed without a message."),
    }
}

fn inspect_repo(tools: &Tools<'_>, folder: &str) -> Inspect {
    let top = tools.git(folder, &["rev-parse", "--show-toplevel"], QUICK_MS);
    let root = top.stdout.trim().to_owned();
    if !top.ok || root.is_empty() {
        return Inspect::Stop(Box::new(unavailable(PrUnavailable::NotRepo)));
    }
    let branch = tools.git(&root, &["rev-parse", "--abbrev-ref", "HEAD"], QUICK_MS);
    let remotes = tools.git(&root, &["remote"], QUICK_MS);
    let name = branch.stdout.trim().to_owned();
    if !branch.ok || name.is_empty() || name == "HEAD" {
        return Inspect::Stop(Box::new(unavailable(PrUnavailable::Detached)));
    }
    let remote = remotes
        .stdout
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty());
    match remote {
        Some(remote) => Inspect::Repo(Repo {
            root,
            branch: name,
            remote: remote.to_owned(),
        }),
        None => Inspect::Stop(Box::new(unavailable(PrUnavailable::NoRemote))),
    }
}

/// gh is installed and signed in, or the state to show instead.
fn signed_in(tools: &Tools<'_>, root: &str) -> Option<Overview> {
    let auth = tools.gh(root, &["auth", "status"], QUICK_MS);
    if auth.missing {
        return Some(unavailable(PrUnavailable::GhMissing));
    }
    if auth.ok {
        return None;
    }
    Some(match classify_gh_failure(&auth.message) {
        Some(GhProblem::NoRemote) => unavailable(PrUnavailable::NoRemote),
        _ => unavailable(PrUnavailable::SignedOut),
    })
}

fn review_feedback(
    tools: &Tools<'_>,
    root: &str,
    number: u64,
    summaries: Vec<PrComment>,
) -> Vec<PrComment> {
    let path = format!("repos/{{owner}}/{{repo}}/pulls/{number}/comments?per_page=100");
    let comments = tools.gh(root, &["api", &path], QUICK_MS);
    let mut all = summaries;
    if comments.ok {
        all.extend(parse_review_comments(&comments.stdout));
    }
    all
}

/// The overview of the pull request for the folder's branch.
pub fn pr_overview(tools: &Tools<'_>, folder: &str) -> Overview {
    let repo = match inspect_repo(tools, folder) {
        Inspect::Repo(repo) => repo,
        Inspect::Stop(stop) => return *stop,
    };
    if let Some(blocked) = signed_in(tools, &repo.root) {
        return blocked;
    }
    let view = tools.gh(&repo.root, &["pr", "view", "--json", PR_FIELDS], QUICK_MS);
    let problem = if view.ok {
        None
    } else {
        classify_gh_failure(&view.message)
    };
    match problem {
        Some(GhProblem::NoPr) => {
            return Overview::Ready {
                branch: repo.branch,
                remote: repo.remote,
                pr: None,
                checks: Vec::new(),
                comments: Vec::new(),
            }
        }
        Some(GhProblem::SignedOut) => return unavailable(PrUnavailable::SignedOut),
        Some(GhProblem::NoRemote) => return unavailable(PrUnavailable::NoRemote),
        _ => {}
    }
    let Some(pr) = view.ok.then(|| parse_pr_info(&view.stdout)).flatten() else {
        return failed(&view.message);
    };
    let number = pr.number.to_string();
    let checks = tools.gh(
        &repo.root,
        &[
            "pr",
            "checks",
            &number,
            "--json",
            "name,workflow,bucket,link",
        ],
        QUICK_MS,
    );
    let summaries = parse_review_summaries(&view.stdout);
    let comments = review_feedback(tools, &repo.root, pr.number, summaries);
    Overview::Ready {
        branch: repo.branch,
        remote: repo.remote,
        pr: Some(Box::new(pr)),
        checks: parse_checks(&checks.stdout),
        comments,
    }
}

fn publish_branch(tools: &Tools<'_>, repo: &Repo) -> Option<String> {
    let target = format!("HEAD:refs/heads/{}", repo.branch);
    let push = tools.git(
        &repo.root,
        &["push", "--set-upstream", &repo.remote, &target],
        SLOW_MS,
    );
    if push.ok {
        None
    } else {
        Some(format!(
            "Could not push {} to {}: {}",
            repo.branch,
            repo.remote,
            or_fallback(&push.message, "git push failed.")
        ))
    }
}

fn create_pr(
    tools: &Tools<'_>,
    repo: &Repo,
    title: &str,
    body: &str,
    base: &str,
    draft: bool,
) -> ActionResult {
    if let Some(problem) = publish_branch(tools, repo) {
        return ActionResult::Refused { error: problem };
    }
    let title_arg = format!("--title={}", title.trim());
    let body_arg = format!("--body={body}");
    let base_arg = format!("--base={base}");
    let mut args = vec!["pr", "create", &title_arg, &body_arg];
    if !base.is_empty() {
        args.push(&base_arg);
    }
    if draft {
        args.push("--draft");
    }
    let run = tools.gh(&repo.root, &args, SLOW_MS);
    if !run.ok {
        return ActionResult::Refused {
            error: or_fallback(&run.message, "gh could not open the pull request."),
        };
    }
    let url = run
        .stdout
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("https://"))
        .map(str::to_owned);
    ActionResult::Done {
        message: "Pull request opened.".into(),
        url,
    }
}

fn merge_pr(
    tools: &Tools<'_>,
    root: &str,
    number: u64,
    head_sha: &str,
    method: MergeMethod,
) -> ActionResult {
    let current = tools.gh(root, &["pr", "view", "--json", PR_FIELDS], QUICK_MS);
    let pr = current.ok.then(|| parse_pr_info(&current.stdout)).flatten();
    let Some(pr) = pr.filter(|pr| pr.number == number) else {
        return ActionResult::Refused {
            error: "The pull request for this branch is not the one you confirmed. Reload the tab."
                .into(),
        };
    };
    if pr.state != "OPEN" {
        return ActionResult::Refused {
            error: format!(
                "Pull request #{} is already {}.",
                pr.number,
                pr.state.to_lowercase()
            ),
        };
    }
    if !pr.head_sha.eq_ignore_ascii_case(head_sha) {
        return ActionResult::Refused {
            error: "The branch changed since you opened this tab. Reload it and confirm again."
                .into(),
        };
    }
    let number_arg = number.to_string();
    let method_arg = format!("--{}", method.flag());
    let head_arg = format!("--match-head-commit={head_sha}");
    let run = tools.gh(
        root,
        &["pr", "merge", &number_arg, &method_arg, &head_arg],
        SLOW_MS,
    );
    if run.ok {
        ActionResult::Done {
            message: format!("Merged #{number}."),
            url: None,
        }
    } else {
        ActionResult::Refused {
            error: or_fallback(&run.message, "gh could not merge the pull request."),
        }
    }
}

/// The reply to a pull request request: an overview, or the outcome of a create or merge.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FlowReply {
    Overview(Box<Overview>),
    Action(ActionResult),
}

/// Runs a pull request request through gh. The folder must already be a known project.
pub fn run_pr_flow(tools: &Tools<'_>, request: &PrRequest) -> FlowReply {
    match request {
        PrRequest::Overview { folder } => FlowReply::Overview(Box::new(pr_overview(tools, folder))),
        PrRequest::Create {
            folder,
            title,
            body,
            base,
            draft,
        } => {
            if let Some(problem) = request_problem_create(title, body, base) {
                return FlowReply::Action(ActionResult::Refused {
                    error: problem.into(),
                });
            }
            FlowReply::Action(match act_on_repo(tools, folder) {
                Ok(repo) => create_pr(tools, &repo, title, body, base, *draft),
                Err(refused) => refused,
            })
        }
        PrRequest::Merge {
            folder,
            number,
            head_sha,
            method,
        } => {
            if let Some(problem) = request_problem_merge(*number, head_sha) {
                return FlowReply::Action(ActionResult::Refused {
                    error: problem.into(),
                });
            }
            FlowReply::Action(match act_on_repo(tools, folder) {
                Ok(repo) => merge_pr(tools, &repo.root, *number, head_sha, *method),
                Err(refused) => refused,
            })
        }
    }
}

fn act_on_repo(tools: &Tools<'_>, folder: &str) -> Result<Repo, ActionResult> {
    let repo = match inspect_repo(tools, folder) {
        Inspect::Repo(repo) => repo,
        Inspect::Stop(stop) => {
            return Err(ActionResult::Refused {
                error: match *stop {
                    Overview::Unavailable { message, .. } => message,
                    _ => "Not a repository.".into(),
                },
            })
        }
    };
    match signed_in(tools, &repo.root) {
        Some(Overview::Unavailable { message, .. }) => {
            Err(ActionResult::Refused { error: message })
        }
        _ => Ok(repo),
    }
}
