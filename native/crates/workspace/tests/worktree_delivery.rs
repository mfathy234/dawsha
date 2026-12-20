//! Worktrees for a pull request or a work item: the head commit, the default-branch base and the guards on names.

mod common;

use common::{add_worktree, commit_file, git, repo_with_origin};
use dawsha_workspace::{
    delivery_worktree, DeliveryProvider, DeliveryRequest, DeliverySource, PendingWorktrees,
    PullRequestHead, WorkItemTitle, WorktreeStore,
};
use std::time::Instant;

struct FakeProvider {
    github: bool,
    pr: PullRequestHead,
}

impl DeliveryProvider for FakeProvider {
    fn is_github(&self) -> bool {
        self.github
    }
    fn pull_request(&self, id: u64) -> Result<PullRequestHead, String> {
        if id == self.pr.id {
            Ok(self.pr.clone())
        } else {
            Err("no such pull request".to_string())
        }
    }
    fn work_item(&self, id: u64) -> Result<WorkItemTitle, String> {
        Ok(WorkItemTitle {
            id,
            title: "Retry behavior".to_string(),
        })
    }
}

fn provider(head_sha: &str) -> FakeProvider {
    FakeProvider {
        github: true,
        pr: PullRequestHead {
            id: 12,
            branch: "feature/pr".to_string(),
            head_sha: head_sha.to_string(),
        },
    }
}

fn store() -> WorktreeStore {
    WorktreeStore::new(PendingWorktrees::new(Vec::new(), Box::new(|_| {})))
}

fn request(folder: &str, remote: &str, short: &str, source: DeliverySource) -> DeliveryRequest {
    DeliveryRequest {
        folder: folder.to_string(),
        remote: remote.to_string(),
        short: short.to_string(),
        source,
    }
}

#[test]
fn starts_a_work_item_from_the_remote_default_branch_and_warns_when_the_fetch_is_refused() {
    let (repo, _origin) = repo_with_origin("dv-item");
    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(
        &repo,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    let created = delivery_worktree(
        &mut store(),
        &provider(""),
        &request(
            &repo.to_string_lossy(),
            "origin",
            "abcd12",
            DeliverySource::WorkItem(19),
        ),
        Instant::now(),
    )
    .expect("work item worktree");
    assert_eq!(created.branch, "preset/item-19-retry-behavior-abcd12");
    let warning = created
        .warning
        .expect("a warning when the remote cannot be fetched");
    assert!(warning.contains("local copy of the remote default branch"));
    assert!(std::path::Path::new(&created.path).join("a.txt").exists());
}

#[test]
fn starts_a_pull_request_on_its_head_commit_and_names_the_branch_after_it() {
    let (repo, _origin) = repo_with_origin("dv-pr");
    let tree = add_worktree(&repo, "reviewed");
    commit_file(&tree, "review.txt", "review\n");
    let head = git(&tree, &["rev-parse", "HEAD"]);
    let created = delivery_worktree(
        &mut store(),
        &provider(&head),
        &request(
            &repo.to_string_lossy(),
            "origin",
            "abcd12",
            DeliverySource::PullRequest(12),
        ),
        Instant::now(),
    )
    .expect("pull request worktree");
    assert_eq!(created.branch, "preset/pr-12-abcd12");
    assert!(created.warning.is_none());
    assert!(std::path::Path::new(&created.path)
        .join("review.txt")
        .exists());
}

#[test]
fn refuses_a_pull_request_whose_head_cannot_be_fetched() {
    let (repo, _origin) = repo_with_origin("dv-missing");
    let unknown = "f".repeat(40);
    let error = delivery_worktree(
        &mut store(),
        &provider(&unknown),
        &request(
            &repo.to_string_lossy(),
            "origin",
            "abcd12",
            DeliverySource::PullRequest(12),
        ),
        Instant::now(),
    )
    .expect_err("unreachable head");
    assert_eq!(
        error,
        "Could not fetch the head of PR #12. Check the project's Git access and try again."
    );
}

#[test]
fn refuses_a_remote_name_git_would_read_as_an_option_and_a_bad_worktree_id() {
    let (repo, _origin) = repo_with_origin("dv-guards");
    let folder = repo.to_string_lossy().into_owned();
    let bad_remote = delivery_worktree(
        &mut store(),
        &provider(""),
        &request(&folder, "-upload", "abcd12", DeliverySource::WorkItem(19)),
        Instant::now(),
    );
    assert_eq!(
        bad_remote.expect_err("bad remote"),
        "The Git remote name is invalid."
    );
    let bad_id = delivery_worktree(
        &mut store(),
        &provider(""),
        &request(
            &folder,
            "origin",
            "NOT-A-SHORT-ID",
            DeliverySource::WorkItem(19),
        ),
        Instant::now(),
    );
    assert_eq!(bad_id.expect_err("bad id"), "The worktree id is invalid.");
}
