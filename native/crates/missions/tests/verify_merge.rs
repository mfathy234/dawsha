//! Verification gate runs, task branch diffs, merge-back safety, sweeping of stale folders, and the verification fields the store keeps.

mod common;

use common::{live_limits, plan, temp_folder};
use dawsha_missions::dispatch::Outcome;
use dawsha_missions::merge::{diff_task, merge_task, TaskRefs};
use dawsha_missions::model::{valid_verify_command, validate_plan, VerifyStatus};
use dawsha_missions::quota::LimitStore;
use dawsha_missions::store::{now_ms, MissionStore};
use dawsha_missions::verify::{run_verification, sweep_verify_dirs, VerifyInput};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Repo {
    dir: PathBuf,
    repo: PathBuf,
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.org",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn fixture(name: &str) -> Repo {
    let dir = temp_folder(name);
    let repo = dir.join("project");
    std::fs::create_dir_all(&repo).expect("repo folder");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("text.txt"), "before\n").expect("write");
    std::fs::write(repo.join("other.txt"), "other\n").expect("write");
    std::fs::write(repo.join("big.txt"), "x\n").expect("write");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "initial"]);
    Repo { dir, repo }
}

/// A mission branch that edits files, then the checkout returns to main. Returns the refs a merge needs.
fn mission_branch(f: &Repo, edit: impl FnOnce(&Path)) -> TaskRefs {
    let base = git(&f.repo, &["rev-parse", "HEAD"]);
    git(&f.repo, &["checkout", "-q", "-b", "mission/m1/a-t1"]);
    edit(&f.repo);
    git(&f.repo, &["add", "."]);
    git(&f.repo, &["commit", "-qm", "feat: task"]);
    let checkpoint = git(&f.repo, &["rev-parse", "HEAD"]);
    git(&f.repo, &["checkout", "-q", "main"]);
    TaskRefs {
        repo: f.repo.clone(),
        base,
        checkpoint,
        branch: "mission/m1/a-t1".into(),
        task_id: "a".into(),
    }
}

fn live() -> LimitStore {
    live_limits(1.0, now_ms())
}

fn verify(
    f: &Repo,
    sha: &str,
    command: &str,
    timeout: Option<std::time::Duration>,
) -> dawsha_missions::verify::VerifyResult {
    run_verification(&VerifyInput {
        repo: f.repo.clone(),
        sha: sha.into(),
        command: command.into(),
        root_dir: f.dir.join("profile"),
        timeout,
        cancel: None,
    })
}

fn pass_command() -> &'static str {
    if cfg!(windows) {
        "findstr /B after text.txt"
    } else {
        "grep -q ^after text.txt"
    }
}

fn fail_command(text: &str) -> String {
    if cfg!(windows) {
        format!("echo {text} & exit 3")
    } else {
        format!("echo {text}; exit 3")
    }
}

fn long_sleep() -> &'static str {
    if cfg!(windows) {
        "ping -n 30 127.0.0.1 >nul"
    } else {
        "sleep 30"
    }
}

fn print_big() -> &'static str {
    if cfg!(windows) {
        "type big.txt"
    } else {
        "cat big.txt"
    }
}

#[test]
fn accepts_a_short_single_line_command_and_rejects_everything_else() {
    assert!(valid_verify_command("npm test -- --run"));
    assert!(!valid_verify_command(""));
    assert!(!valid_verify_command("   "));
    assert!(!valid_verify_command("a\nb"));
    assert!(!valid_verify_command("a\0b"));
    assert!(!valid_verify_command(&"x".repeat(301)));
    assert!(valid_verify_command(&"x".repeat(300)));
}

#[test]
fn validates_the_command_inside_a_plan() {
    let with = |command: Option<&str>| {
        let mut p = plan();
        p.tasks[0].verify_command = command.map(str::to_string);
        p
    };
    assert!(validate_plan(&with(Some("npm test"))).is_ok());
    assert!(validate_plan(&with(None)).is_ok());
    assert!(validate_plan(&with(Some("one\ntwo"))).is_err());
    assert!(validate_plan(&with(Some(" "))).is_err());
}

#[test]
fn keeps_verification_and_merge_state_and_reads_old_missions_without_them() {
    let mut store = MissionStore::open_in_memory().unwrap();
    let mut p = plan();
    p.tasks[0].verify_command = Some("npm test".into());
    let id = store.create(p).unwrap();
    let view = store.list(&HashSet::new()).unwrap()[0].tasks[0].clone();
    assert_eq!(view.verify_status, None);
    assert_eq!(view.merged_at, None);
    store.approve(&id, 0).unwrap();
    let claim = store
        .claim(&id, &live(), now_ms(), &|_, _, _| true)
        .unwrap()
        .unwrap();
    store
        .checkpoint(&id, &claim.token, &"b".repeat(40))
        .unwrap();
    store
        .verification(&id, &claim.token, VerifyStatus::Failed, "boom")
        .unwrap();
    let view = store.list(&HashSet::new()).unwrap()[0].tasks[0].clone();
    assert_eq!(
        (view.verify_status, view.verify_output.as_deref()),
        (Some(VerifyStatus::Failed), Some("boom"))
    );
    assert!(store.read(&id).unwrap().progress[0]
        .feedback
        .as_deref()
        .unwrap_or("")
        .contains("boom"));
    store
        .finish(
            &id,
            &claim.token,
            Outcome::Failed,
            now_ms(),
            Some("Verification command failed."),
            None,
        )
        .unwrap();
    assert_eq!(
        store.list(&HashSet::new()).unwrap()[0].tasks[0].state,
        "queued"
    );
    assert!(store.merged(&id, "a", now_ms()).is_err());
}

#[test]
fn records_the_merge_only_for_a_finished_task_with_a_branch() {
    let mut store = MissionStore::open_in_memory().unwrap();
    let id = store.create(plan()).unwrap();
    store.approve(&id, 0).unwrap();
    let claim = store
        .claim(&id, &live(), now_ms(), &|_, _, _| true)
        .unwrap()
        .unwrap();
    store
        .checkpoint(&id, &claim.token, &"b".repeat(40))
        .unwrap();
    store
        .finish(
            &id,
            &claim.token,
            Outcome::Passed,
            now_ms(),
            Some("saved"),
            Some("mission/m/a-t"),
        )
        .unwrap();
    let review = store
        .claim(&id, &live(), now_ms(), &|_, _, _| true)
        .unwrap()
        .unwrap();
    store
        .finish(
            &id,
            &review.token,
            Outcome::Passed,
            now_ms(),
            Some("ok"),
            None,
        )
        .unwrap();
    store.merged(&id, "a", 123).unwrap();
    let view = &store.list(&HashSet::new()).unwrap()[0];
    assert_eq!(view.tasks[0].merged_at, Some(123));
    assert!(view.events[0].action.contains("Merged a"));
}

#[test]
fn runs_the_command_against_the_checkpoint_and_removes_the_worktree() {
    let f = fixture("verify-run");
    let refs = mission_branch(&f, |repo| {
        std::fs::write(repo.join("text.txt"), "after\n").unwrap()
    });
    assert_eq!(
        verify(&f, &refs.checkpoint, pass_command(), None).status,
        VerifyStatus::Passed
    );
    let failed = verify(&f, &refs.base, &fail_command("nope"), None);
    assert_eq!(failed.status, VerifyStatus::Failed);
    assert!(failed.output.contains("nope"));
    assert!(failed.output.contains("code 3"));
    assert_eq!(
        std::fs::read_dir(f.dir.join("profile"))
            .map(|d| d.count())
            .unwrap_or(0),
        0
    );
    assert_eq!(
        git(&f.repo, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        1
    );
}

#[test]
fn times_out_caps_output_and_rejects_bad_input() {
    let f = fixture("verify-limits");
    let head = git(&f.repo, &["rev-parse", "HEAD"]);
    let timeout = verify(
        &f,
        &head,
        long_sleep(),
        Some(std::time::Duration::from_millis(600)),
    );
    assert_eq!(timeout.status, VerifyStatus::Failed);
    assert!(timeout.output.contains("Timed out"));
    std::fs::write(f.repo.join("big.txt"), "x".repeat(100_000)).unwrap();
    git(&f.repo, &["commit", "-qam", "big"]);
    let big_head = git(&f.repo, &["rev-parse", "HEAD"]);
    let big = verify(&f, &big_head, print_big(), None);
    assert_eq!(big.status, VerifyStatus::Passed);
    assert!(big.output.encode_utf16().count() < 17000);
    assert!(big.output.contains("truncated"));
    assert_eq!(
        verify(&f, "nope", "exit 0", None).status,
        VerifyStatus::Error
    );
    assert_eq!(verify(&f, &head, "a\nb", None).status, VerifyStatus::Error);
    assert_eq!(
        verify(&f, &"f".repeat(40), "git --version", None).status,
        VerifyStatus::Error
    );
}

#[test]
fn lists_the_changed_files_and_bounded_patches() {
    let f = fixture("diff");
    let refs = mission_branch(&f, |repo| {
        std::fs::write(repo.join("text.txt"), "after\n").unwrap()
    });
    let diff = diff_task(&refs).unwrap();
    assert_eq!(
        (diff.branch.as_str(), diff.target.as_str(), diff.truncated),
        ("mission/m1/a-t1", "main", false)
    );
    assert_eq!(diff.files.len(), 1);
    assert_eq!(
        (diff.files[0].path.as_str(), diff.files[0].status.as_str()),
        ("text.txt", "modified")
    );
    assert!(diff.files[0].patch.contains("+after"));
    assert!(diff.stat.contains("text.txt"));
}

#[test]
fn shortens_very_large_patches() {
    let f = fixture("diff-big");
    let refs = mission_branch(&f, |repo| {
        std::fs::write(repo.join("text.txt"), "line\n".repeat(20000)).unwrap()
    });
    let diff = diff_task(&refs).unwrap();
    assert!(diff.files[0].patch.chars().count() < 21000);
    assert!(diff.truncated);
}

#[test]
fn refuses_a_branch_that_moved_or_a_malformed_reference() {
    let f = fixture("refuse");
    let refs = mission_branch(&f, |repo| {
        std::fs::write(repo.join("text.txt"), "after\n").unwrap()
    });
    assert!(diff_task(&TaskRefs {
        branch: "main".into(),
        ..refs.clone()
    })
    .is_err());
    assert!(diff_task(&TaskRefs {
        checkpoint: refs.base.clone(),
        ..refs.clone()
    })
    .unwrap_err()
    .contains("moved"));
    assert!(merge_task(&TaskRefs {
        repo: PathBuf::from("relative"),
        ..refs.clone()
    })
    .is_err());
}

#[test]
fn merges_cleanly_with_a_merge_commit_on_the_current_branch() {
    let f = fixture("merge");
    let refs = mission_branch(&f, |repo| {
        std::fs::write(repo.join("text.txt"), "after\n").unwrap()
    });
    std::fs::write(f.repo.join("other.txt"), "changed elsewhere\n").unwrap();
    git(&f.repo, &["commit", "-qam", "main moves on"]);
    let result = merge_task(&refs).unwrap();
    assert_eq!(
        (result.branch.as_str(), result.target.as_str()),
        ("mission/m1/a-t1", "main")
    );
    assert_eq!(
        std::fs::read_to_string(f.repo.join("text.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "after\n"
    );
    assert_eq!(
        git(&f.repo, &["rev-list", "--parents", "-n", "1", "HEAD"])
            .split(' ')
            .count(),
        3
    );
    assert_eq!(git(&f.repo, &["status", "--porcelain"]), "");
    assert_eq!(merge_task(&refs).unwrap().commit, result.commit);
}

#[test]
fn aborts_on_a_conflict_and_leaves_the_project_unchanged() {
    let f = fixture("conflict");
    let refs = mission_branch(&f, |repo| {
        std::fs::write(repo.join("text.txt"), "task version\n").unwrap()
    });
    std::fs::write(f.repo.join("text.txt"), "main version\n").unwrap();
    git(&f.repo, &["commit", "-qam", "main edit"]);
    let head = git(&f.repo, &["rev-parse", "HEAD"]);
    let error = merge_task(&refs).unwrap_err();
    assert!(
        error.contains("Conflicts in text.txt") && error.contains("unchanged"),
        "{error}"
    );
    assert_eq!(git(&f.repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&f.repo, &["status", "--porcelain"]), "");
    assert!(!f.repo.join(".git").join("MERGE_HEAD").exists());
    assert_eq!(
        std::fs::read_to_string(f.repo.join("text.txt")).unwrap(),
        "main version\n"
    );
}

#[test]
fn refuses_when_touched_files_have_uncommitted_changes_or_head_is_detached() {
    let f = fixture("dirty");
    let refs = mission_branch(&f, |repo| {
        std::fs::write(repo.join("text.txt"), "after\n").unwrap()
    });
    std::fs::write(f.repo.join("text.txt"), "unsaved\n").unwrap();
    let error = merge_task(&refs).unwrap_err();
    assert!(
        error.contains("Uncommitted changes") && error.contains("text.txt"),
        "{error}"
    );
    assert_eq!(
        std::fs::read_to_string(f.repo.join("text.txt")).unwrap(),
        "unsaved\n"
    );
    git(&f.repo, &["checkout", "-q", "text.txt"]);
    git(&f.repo, &["checkout", "-q", "--detach"]);
    assert!(merge_task(&refs).unwrap_err().contains("not on a branch"));
}

#[test]
fn sweeps_stale_verify_folders_and_leaves_other_folders_alone() {
    let f = fixture("sweep");
    let root = f.dir.join("sweep");
    std::fs::create_dir_all(root.join("verify-old").join("checkout")).unwrap();
    std::fs::create_dir_all(root.join("job-keep")).unwrap();
    assert_eq!(sweep_verify_dirs(&root, std::slice::from_ref(&f.repo)), 1);
    let left: Vec<String> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["job-keep"]);
    assert_eq!(sweep_verify_dirs(&f.dir.join("missing"), &[]), 0);
}

#[test]
fn clears_a_pending_verification_when_the_task_is_recovered() {
    let mut store = MissionStore::open_in_memory().unwrap();
    let mut p = plan();
    p.tasks[0].verify_command = Some("npm test".into());
    let id = store.create(p).unwrap();
    store.approve(&id, 0).unwrap();
    let claim = store
        .claim(&id, &live(), now_ms(), &|_, _, _| true)
        .unwrap()
        .unwrap();
    store
        .checkpoint(&id, &claim.token, &"b".repeat(40))
        .unwrap();
    store
        .verification(&id, &claim.token, VerifyStatus::Pending, "")
        .unwrap();
    store.pause(&id).unwrap();
    store.recover(&id, &claim.token, now_ms()).unwrap();
    assert_eq!(
        store.list(&HashSet::new()).unwrap()[0].tasks[0].verify_status,
        None
    );
}

#[test]
fn does_not_suggest_git_merge_abort_when_no_merge_was_started() {
    let f = fixture("no-abort");
    let refs = mission_branch(&f, |repo| {
        std::fs::write(repo.join("text.txt"), "task version\n").unwrap()
    });
    std::fs::write(f.repo.join("text.txt"), "main version\n").unwrap();
    git(&f.repo, &["commit", "-qam", "main edit"]);
    let error = merge_task(&refs).unwrap_err();
    assert!(!error.contains("git merge --abort"), "{error}");
}
