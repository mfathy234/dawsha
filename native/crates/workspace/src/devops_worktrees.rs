//! The worktree a pull request or work item starts in: the pull request's head commit, or the remote's default branch.
//! Provider calls go through `DeliveryProvider`, so the Git side stays here and the hosted service stays behind the trait.

use crate::session_worktree::{create_session_worktree, SessionStart, SessionWorktree};
use crate::worktree_git::{git, GitRun, GIT_TIMEOUT, NETWORK_TIMEOUT};
use crate::worktree_names::{is_short_id, work_item_branch_label};
use crate::worktree_store::WorktreeStore;
use std::path::Path;
use std::time::{Duration, Instant};

const LS_REMOTE_TIMEOUT: Duration = Duration::from_secs(30);
const NETWORK_OPTIONS: [&str; 4] = [
    "-c",
    "protocol.file.allow=never",
    "-c",
    "protocol.ext.allow=never",
];

/// A pull request as the delivery needs it: its number, source branch and head commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestHead {
    pub id: u64,
    pub branch: String,
    pub head_sha: String,
}

/// A work item's number and title, which name its branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkItemTitle {
    pub id: u64,
    pub title: String,
}

/// What a delivery worktree is made for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeliverySource {
    PullRequest(u64),
    WorkItem(u64),
}

/// The hosted-service calls a delivery worktree needs.
pub trait DeliveryProvider {
    /// Whether the remote is GitHub, whose pull request refs are `refs/pull/<id>/head`; Azure DevOps uses `refs/pull/<id>/merge`.
    fn is_github(&self) -> bool;
    /// The pull request's branch and head commit.
    fn pull_request(&self, id: u64) -> Result<PullRequestHead, String>;
    /// The work item's number and title.
    fn work_item(&self, id: u64) -> Result<WorkItemTitle, String>;
}

fn network_args<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    NETWORK_OPTIONS
        .iter()
        .copied()
        .chain(rest.iter().copied())
        .collect()
}

fn git_network(folder: &Path, rest: &[&str], timeout: Duration) -> GitRun {
    git(folder, &network_args(rest), timeout)
}

fn commit_exists(folder: &Path, commit: &str) -> bool {
    git(
        folder,
        &["cat-file", "-e", &format!("{commit}^{{commit}}")],
        GIT_TIMEOUT,
    )
    .ok
}

/// A remote name git will accept on the command line: letters, digits, dot, dash and underscore, never a leading dash.
fn is_safe_remote_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

fn is_commit_text(value: &str) -> bool {
    (40..=64).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn pull_request_commit(
    folder: &Path,
    remote: &str,
    provider: &dyn DeliveryProvider,
    pr: &PullRequestHead,
) -> Option<String> {
    if !is_commit_text(&pr.head_sha) {
        return None;
    }
    if commit_exists(folder, &pr.head_sha) {
        return Some(pr.head_sha.clone());
    }
    if !is_safe_remote_name(remote) {
        return None;
    }
    let branch_ref = format!("refs/heads/{}", pr.branch);
    let refs = if provider.is_github() {
        vec![format!("refs/pull/{}/head", pr.id), branch_ref]
    } else {
        vec![branch_ref, format!("refs/pull/{}/merge", pr.id)]
    };
    for reference in refs {
        if !git(folder, &["check-ref-format", &reference], GIT_TIMEOUT).ok {
            continue;
        }
        git_network(
            folder,
            &[
                "fetch",
                "--no-tags",
                "--no-recurse-submodules",
                "--",
                remote,
                &reference,
            ],
            NETWORK_TIMEOUT,
        );
        if commit_exists(folder, &pr.head_sha) {
            return Some(pr.head_sha.clone());
        }
    }
    None
}

/// The default branch a remote reports with `ls-remote --symref`, as `refs/heads/<name>`.
fn remote_default_branch(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let name = line.strip_prefix("ref: ")?.strip_suffix("\tHEAD")?;
        (name.starts_with("refs/heads/") && !name.contains(['\t', '\r'])).then(|| name.to_string())
    })
}

fn branch_name(reference: &str) -> &str {
    reference.strip_prefix("refs/heads/").unwrap_or(reference)
}

fn rev_parse_commit(folder: &Path, reference: &str) -> Option<String> {
    let run = git(
        folder,
        &["rev-parse", "--verify", &format!("{reference}^{{commit}}")],
        GIT_TIMEOUT,
    );
    run.ok.then_some(run.stdout)
}

/// The commit a work item starts from: the remote's default branch fetched now, else its local copy, with a warning when
/// the fetch failed.
fn work_item_base(folder: &Path, remote: &str) -> (Option<String>, Option<String>) {
    let tracking_head = format!("refs/remotes/{remote}/HEAD");
    let mut base_ref = tracking_head.clone();
    let mut warning = Some(format!(
        "Could not fetch the default branch for {remote}. The session uses the local copy of the remote default branch."
    ));
    let discovered = git_network(
        folder,
        &["ls-remote", "--symref", "--", remote, "HEAD"],
        LS_REMOTE_TIMEOUT,
    );
    let remote_head = discovered
        .ok
        .then(|| remote_default_branch(&discovered.stdout))
        .flatten();
    if let Some(remote_head) =
        remote_head.filter(|head| git(folder, &["check-ref-format", head], GIT_TIMEOUT).ok)
    {
        let tracking_ref = format!("refs/remotes/{remote}/{}", branch_name(&remote_head));
        let refspec = format!("+{remote_head}:{tracking_ref}");
        let fetched = git_network(
            folder,
            &[
                "fetch",
                "--no-tags",
                "--no-recurse-submodules",
                "--no-write-fetch-head",
                "--",
                remote,
                &refspec,
            ],
            NETWORK_TIMEOUT,
        );
        base_ref = tracking_ref;
        if fetched.ok {
            warning = None;
        }
    }
    if let Some(commit) = rev_parse_commit(folder, &base_ref) {
        return (Some(commit), warning);
    }
    if warning.is_some() && base_ref != tracking_head {
        if let Some(commit) = rev_parse_commit(folder, &tracking_head) {
            return (Some(commit), warning);
        }
    }
    (None, warning)
}

/// Where a delivery worktree comes from: the folder, the Git remote, the worktree id and the pull request or work item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryRequest {
    pub folder: String,
    pub remote: String,
    pub short: String,
    pub source: DeliverySource,
}

/// A worktree for a pull request (on its head commit) or a work item (on the remote's default branch), named after the source.
pub fn delivery_worktree(
    store: &mut WorktreeStore,
    provider: &dyn DeliveryProvider,
    request: &DeliveryRequest,
    now: Instant,
) -> Result<SessionWorktree, String> {
    let (folder, remote, short, source) = (
        request.folder.as_str(),
        request.remote.as_str(),
        request.short.as_str(),
        &request.source,
    );
    if !is_short_id(short) {
        return Err("The worktree id is invalid.".to_string());
    }
    let path = Path::new(folder);
    match source {
        DeliverySource::PullRequest(id) => {
            let pr = provider.pull_request(*id)?;
            let commit = pull_request_commit(path, remote, provider, &pr).ok_or_else(|| {
                format!("Could not fetch the head of PR #{}. Check the project's Git access and try again.", pr.id)
            })?;
            let start = SessionStart {
                commit,
                branch_label: format!("pr-{}", pr.id),
            };
            create_session_worktree(store, folder, short, Some(&start), now)
        }
        DeliverySource::WorkItem(id) => {
            if !is_safe_remote_name(remote) {
                return Err("The Git remote name is invalid.".to_string());
            }
            let item = provider.work_item(*id)?;
            let (base, warning) = work_item_base(path, remote);
            let Some(commit) = base else {
                return Err(format!(
                    "The default branch for {remote} could not be fetched and its local copy is unavailable."
                ));
            };
            let start = SessionStart {
                commit,
                branch_label: work_item_branch_label(item.id, &item.title),
            };
            let mut created = create_session_worktree(store, folder, short, Some(&start), now)?;
            created.warning = warning;
            Ok(created)
        }
    }
}
