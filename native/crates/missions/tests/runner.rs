//! The task runner against a real temporary repository: edits are scoped, reviewed, combined and cleaned up, and bad answers are refused.

mod common;

use common::temp_folder;
use dawsha_missions::dispatch::Outcome;
use dawsha_missions::model::{MissionTask, Worker};
use dawsha_missions::provider::{CallError, WorkerCall};
use dawsha_missions::runner::{keep_line_endings, run_mission_task, MissionRun, RunResult};
use dawsha_missions::state::Phase;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

type Answer = Box<dyn Fn(&str) -> Result<String, CallError> + Send + Sync>;

/// A worker that answers with a fixed script and counts how often it was asked.
struct Scripted {
    answer: Answer,
    calls: AtomicUsize,
}

impl Scripted {
    fn new(answer: impl Fn(&str) -> Result<String, CallError> + Send + Sync + 'static) -> Self {
        Scripted {
            answer: Box::new(answer),
            calls: AtomicUsize::new(0),
        }
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl WorkerCall for Scripted {
    fn call(
        &self,
        _worker: &Worker,
        prompt: &str,
        _cwd: &Path,
        _cancel: &AtomicBool,
    ) -> Result<String, CallError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        (self.answer)(prompt)
    }
}

fn git_in(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "core.autocrlf=false",
            "-c",
            "user.name=Test User",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git should run");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn edit(path: &str, content: &str) -> String {
    format!(r#"{{"files":[{{"path":"{path}","content":"{content}"}}]}}"#)
}

struct Fixture {
    dir: PathBuf,
    repo: PathBuf,
    job: MissionRun,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture(name: &str) -> Fixture {
    let dir = temp_folder(name);
    let repo = dir.join("project");
    std::fs::create_dir_all(&repo).expect("repo folder");
    git_in(&repo, &["init", "-q"]);
    std::fs::write(repo.join("text.txt"), "before").expect("write file");
    git_in(&repo, &["add", "text.txt"]);
    git_in(&repo, &["commit", "-qm", "initial"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let job = MissionRun {
        root_dir: dir.join("profile"),
        mission_id: "11111111-2222-3333-4444-555555555555".into(),
        token: "aaaaaaaa-0000-0000-0000-000000000001".into(),
        task: MissionTask {
            id: "a".into(),
            title: "Update".into(),
            milestone: "first".into(),
            repo: repo.to_string_lossy().into_owned(),
            paths: vec!["text.txt".into()],
            needs: vec![],
            tests: vec!["Check text".into()],
            minutes: 15,
            quota: 5,
            verify_command: None,
        },
        worker: Worker {
            id: "dev".into(),
            provider: "codex".into(),
            model: None,
        },
        instructions: "Be helpful.".into(),
        phase: Phase::Work,
        feedback: None,
        constraints: "No other changes.".into(),
        base,
        checkpoint: None,
        dependencies: vec![],
        cancel: Arc::new(AtomicBool::new(false)),
    };
    Fixture { dir, repo, job }
}

fn with_token(job: &MissionRun, token: &str) -> MissionRun {
    MissionRun {
        token: token.into(),
        ..job.clone()
    }
}

fn run(
    job: &MissionRun,
    answer: impl Fn(&str) -> Result<String, CallError> + Send + Sync + 'static,
) -> RunResult {
    run_mission_task(job, &Scripted::new(answer))
}

#[test]
fn reviews_the_full_change_after_the_worker_has_revised_an_earlier_checkpoint() {
    let f = fixture("revise");
    let initial = run(&f.job, |_| Ok(edit("text.txt", "after")));
    let revised_job = MissionRun {
        checkpoint: initial.sha.clone(),
        feedback: Some("Check item 2".into()),
        ..with_token(&f.job, "aaaaaaaa-0000-0000-0000-000000000002")
    };
    let revised = run(&revised_job, |prompt| {
        assert!(prompt.contains("Check item 2"));
        Ok(edit("text.txt", "fixed"))
    });
    assert_eq!(revised.outcome, Outcome::Passed);
    let review_job = MissionRun {
        phase: Phase::Review,
        checkpoint: revised.sha.clone(),
        ..f.job.clone()
    };
    let review = run(&review_job, |prompt| {
        assert!(prompt.contains("\"content\":\"before\""));
        assert!(prompt.contains("\"content\":\"fixed\""));
        Ok(r#"{"passed":true,"checks":[true]}"#.into())
    });
    assert_eq!(review.outcome, Outcome::Passed);
}

#[test]
fn preserves_the_original_checkout_reviews_a_checkpoint_and_builds_on_it() {
    let f = fixture("checkout");
    std::fs::write(f.repo.join("text.txt"), "unsaved").expect("write");
    let result = run(&f.job, |prompt| {
        assert!(prompt.contains("before"));
        assert!(!prompt.contains("unsaved"));
        Ok(edit("text.txt", "after"))
    });
    assert_eq!(result.outcome, Outcome::Passed);
    let branch = result.branch.clone().expect("branch");
    assert_eq!(
        git_in(&f.repo, &["show", &format!("{branch}:text.txt")]),
        "after"
    );
    assert_eq!(git_in(&f.repo, &["rev-parse", "HEAD"]), f.job.base);
    assert_eq!(git_in(&f.repo, &["status", "--porcelain"]), "M text.txt");
    let sha = result.sha.clone().expect("checkpoint");
    let review = run(
        &MissionRun {
            phase: Phase::Review,
            checkpoint: Some(sha.clone()),
            ..f.job.clone()
        },
        |prompt| {
            assert!(prompt.contains("after"));
            assert!(prompt.contains("before"));
            Ok(r#"{"passed":true,"checks":[true]}"#.into())
        },
    );
    assert_eq!(review.outcome, Outcome::Passed);
    let next = run(
        &MissionRun {
            dependencies: vec![sha.clone()],
            ..with_token(&f.job, "aaaaaaaa-0000-0000-0000-000000000003")
        },
        |prompt| {
            assert!(prompt.contains("after"));
            Ok(edit("text.txt", "final"))
        },
    );
    assert_eq!(next.outcome, Outcome::Passed);
    assert_eq!(
        git_in(
            &f.repo,
            &["show", &format!("{}:text.txt", next.sha.clone().unwrap())]
        ),
        "final"
    );
    assert_eq!(
        git_in(&f.repo, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        1
    );
}

#[test]
fn rejects_extra_paths_secrets_cancellation_and_an_incomplete_review() {
    let f = fixture("reject");
    for answer in [
        edit("../other", "x"),
        edit("other", "x"),
        edit("text.txt", "password=private"),
        edit("text.txt", "before"),
    ] {
        assert_eq!(
            run(&f.job, move |_| Ok(answer.clone())).outcome,
            Outcome::Failed
        );
    }
    let stopped = MissionRun {
        cancel: Arc::new(AtomicBool::new(true)),
        ..f.job.clone()
    };
    let provider = Scripted::new(|_| Ok(edit("text.txt", "after")));
    let result = run_mission_task(&stopped, &provider);
    assert_eq!(result.outcome, Outcome::Failed);
    assert_eq!(provider.calls(), 0);
    let created = run(&f.job, |_| Ok(edit("text.txt", "after")));
    let review = run(
        &MissionRun {
            phase: Phase::Review,
            checkpoint: created.sha.clone(),
            ..f.job.clone()
        },
        |_| Ok(r#"{"passed":true}"#.into()),
    );
    assert_eq!(review.outcome, Outcome::Failed);
}

#[test]
fn combines_disjoint_task_checkpoints_in_an_isolated_index() {
    let f = fixture("combine");
    std::fs::create_dir_all(f.repo.join("src")).expect("src");
    std::fs::write(f.repo.join("src/other.txt"), "old").expect("write");
    git_in(&f.repo, &["add", "src/other.txt"]);
    git_in(&f.repo, &["commit", "-qm", "other"]);
    let base = git_in(&f.repo, &["rev-parse", "HEAD"]);
    let first = run(
        &MissionRun {
            base: base.clone(),
            ..f.job.clone()
        },
        |_| Ok(edit("text.txt", "after")),
    );
    let other_task = MissionTask {
        paths: vec!["src/other.txt".into()],
        ..f.job.task.clone()
    };
    let other = MissionRun {
        base: base.clone(),
        task: other_task,
        token: "aaaaaaaa-0000-0000-0000-000000000004".into(),
        ..f.job.clone()
    };
    let second = run(&other, |_| Ok(edit("src/other.txt", "new")));
    let joined_task = MissionTask {
        paths: vec!["text.txt".into(), "src/other.txt".into()],
        ..f.job.task.clone()
    };
    let joined = run(
        &MissionRun {
            dependencies: vec![first.sha.clone().unwrap(), second.sha.clone().unwrap()],
            task: joined_task,
            base: base.clone(),
            token: "aaaaaaaa-0000-0000-0000-000000000005".into(),
            ..f.job.clone()
        },
        |prompt| {
            assert!(prompt.contains("after"));
            assert!(prompt.contains("\"content\":\"new\""));
            Ok(edit("src/other.txt", "combined"))
        },
    );
    assert_eq!(joined.outcome, Outcome::Passed);
    let sha = joined.sha.clone().unwrap();
    assert_eq!(
        git_in(&f.repo, &["show", &format!("{sha}:text.txt")]),
        "after"
    );
    assert_eq!(
        git_in(&f.repo, &["show", &format!("{sha}:src/other.txt")]),
        "combined"
    );
}

#[test]
fn withholds_sensitive_inputs_identifies_exhausted_providers_and_cancels_in_flight_replies() {
    let f = fixture("sensitive");
    let invalid = MissionRun {
        task: MissionTask {
            paths: vec![".env".into()],
            ..f.job.task.clone()
        },
        ..f.job.clone()
    };
    let provider = Scripted::new(|_| Ok(String::new()));
    assert_eq!(
        run_mission_task(&invalid, &provider).outcome,
        Outcome::Failed
    );
    assert_eq!(provider.calls(), 0);
    assert_eq!(
        run(&f.job, |_| Err(CallError::Quota)).outcome,
        Outcome::Quota
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let result = run(
        &MissionRun {
            cancel,
            ..f.job.clone()
        },
        move |_| {
            flag.store(true, Ordering::SeqCst);
            Ok(edit("text.txt", "after"))
        },
    );
    assert_eq!(result.outcome, Outcome::Failed);
    assert_eq!(git_in(&f.repo, &["branch", "--list", "mission/*"]), "");
}

#[test]
fn rejects_changes_that_would_replace_a_directory_or_descend_through_a_file() {
    let f = fixture("directory");
    let invalid = MissionRun {
        task: MissionTask {
            paths: vec!["text.txt/other".into()],
            ..f.job.task.clone()
        },
        ..f.job.clone()
    };
    let result = run(&invalid, |_| Ok(edit("text.txt/other", "oops")));
    assert_eq!(result.outcome, Outcome::Failed);
    assert_eq!(git_in(&f.repo, &["branch", "--list", "mission/*"]), "");
}

#[test]
fn edits_a_crlf_file_without_rewriting_every_line_and_an_unreachable_reviewer_is_not_a_rejection() {
    let f = fixture("crlf");
    std::fs::write(f.repo.join("crlf.txt"), "one\r\ntwo\r\nthree\r\n").expect("write");
    git_in(&f.repo, &["-c", "core.autocrlf=false", "add", "crlf.txt"]);
    git_in(&f.repo, &["commit", "-qm", "crlf"]);
    let base = git_in(&f.repo, &["rev-parse", "HEAD"]);
    let crlf_job = MissionRun {
        base: base.clone(),
        task: MissionTask {
            paths: vec!["crlf.txt".into()],
            ..f.job.task.clone()
        },
        ..f.job.clone()
    };
    let result = run(&crlf_job, |_| Ok(edit("crlf.txt", "one\\nTWO\\nthree\\n")));
    assert_eq!(result.outcome, Outcome::Passed);
    let sha = result.sha.clone().unwrap();
    assert!(git_in(&f.repo, &["diff", "--numstat", &base, &sha]).ends_with("1\t1\tcrlf.txt"));
    assert!(git_in(&f.repo, &["cat-file", "-p", &format!("{sha}:crlf.txt")]).contains("TWO\r\n"));
    let review_job = |token: &str| MissionRun {
        phase: Phase::Review,
        checkpoint: Some(sha.clone()),
        ..with_token(&crlf_job, token)
    };
    let review = run(&review_job("aaaaaaaa-0000-0000-0000-000000000006"), |_| {
        Err(CallError::Failed("spawn claude ENOENT".into()))
    });
    assert_eq!(review.outcome, Outcome::Unavailable);
    let garbled = run(&review_job("aaaaaaaa-0000-0000-0000-000000000007"), |_| {
        Ok("not json".into())
    });
    assert_eq!(garbled.outcome, Outcome::Unavailable);
    let rejected = run(&review_job("aaaaaaaa-0000-0000-0000-000000000008"), |_| {
        Ok(r#"{"passed":false,"checks":[false]}"#.into())
    });
    assert_eq!(rejected.outcome, Outcome::Failed);
}

#[test]
fn refuses_a_task_whose_prompt_is_past_the_size_cap_with_a_clear_message() {
    let f = fixture("prompt-cap");
    let provider = Scripted::new(|_| Ok(edit("text.txt", "after")));
    let big = MissionRun {
        feedback: Some("x".repeat(1_600_000)),
        ..f.job.clone()
    };
    let result = run_mission_task(&big, &provider);
    assert_eq!(result.outcome, Outcome::Failed);
    assert!(result.summary.contains("too large"));
    assert_eq!(provider.calls(), 0);
}

#[test]
fn keeps_crlf_for_a_crlf_file_and_leaves_lf_files_alone() {
    assert_eq!(
        keep_line_endings(Some("a\r\nb\r\n"), "a\nc\n"),
        "a\r\nc\r\n"
    );
    assert_eq!(
        keep_line_endings(Some("a\r\nb\r\n"), "a\r\nc\n"),
        "a\r\nc\r\n"
    );
    assert_eq!(keep_line_endings(Some("a\nb\n"), "a\nc\n"), "a\nc\n");
    assert_eq!(keep_line_endings(None, "new\n"), "new\n");
}
