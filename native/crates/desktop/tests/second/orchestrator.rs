//! The Orchestrator in the window: who may use its tools, what a task's work must pass before it is merged, and what a
//! restart brings back. Temporary repositories and pretended sessions only.

use dawsha_cli::{PaneCredential, Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::orchestrator::finish::{look, Inspected, Look};
use dawsha_desktop::app::orchestrator::git::{self, Merged, TaskPlace};
use dawsha_desktop::app::orchestrator::{tick, OrchestratorMsg};
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::cli::handle;
use dawsha_desktop::settings::Settings;
use dawsha_orchestrator::plan::Draft;
use dawsha_orchestrator::questions::{self, Asked};
use dawsha_orchestrator::store::Store;
use dawsha_orchestrator::{flow, plan, Agent, Run, RunState, Setup, Size, TaskState, When};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn temp(name: &str) -> PathBuf {
    let folder = std::env::temp_dir()
        .join(format!("dawsha-orchestrator-{}", std::process::id()))
        .join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

fn git_in(folder: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .expect("git");
    assert!(out.status.success(), "{args:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write(folder: &str, file: &str, text: &str) {
    let path = Path::new(folder).join(file);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("folders");
    std::fs::write(path, text).expect("a file");
}

fn repository(root: &Path) -> PathBuf {
    let repo = root.join("shop");
    std::fs::create_dir_all(&repo).expect("a folder");
    git_in(&repo, &["init", "-q", "-b", "main"]);
    git_in(&repo, &["config", "user.name", "Test"]);
    git_in(&repo, &["config", "user.email", "test@example.invalid"]);
    git_in(&repo, &["config", "core.autocrlf", "false"]);
    write(&repo.to_string_lossy(), "src/price.txt", "1\n");
    git_in(&repo, &["add", "-A"]);
    git_in(&repo, &["commit", "-q", "-m", "start"]);
    repo
}

#[test]
fn work_outside_the_list_fails_and_a_conflict_goes_back_to_the_task() {
    let root = temp("merge");
    let repo = repository(&root);
    let project = repo.to_string_lossy().into_owned();
    let start = git_in(&repo, &["rev-parse", "HEAD"]);
    let (branch, _) = git::reserve(&project, &git::branch_of("Loyalty card")).expect("a branch");
    assert_eq!(branch, "dawsha/loyalty-card");

    let place = |task: &str| TaskPlace {
        project: project.clone(),
        collect: root.join("collect"),
        run_branch: branch.clone(),
        task: task.into(),
        held: None,
    };
    let started = |task: &str| {
        let held = git::task_worktree(&place(task)).expect("a worktree");
        TaskPlace {
            held: Some(held),
            ..place(task)
        }
    };
    let looked = |place: &TaskPlace| {
        let (worktree, own) = place.held.clone().expect("a worktree");
        look(&Look {
            project: project.clone(),
            worktree,
            branch: own,
            run_branch: branch.clone(),
            may_change: vec!["src".into()],
            checks: Vec::new(),
            saved: Vec::new(),
            message: place.task.clone(),
            agreed: Vec::new(),
            refused: Vec::new(),
        })
        .expect("looked at")
    };
    let first = started("first");
    let second = started("second");
    let (one, _) = first.held.clone().expect("a worktree");
    let (two, _) = second.held.clone().expect("a worktree");

    write(&one, "src/price.txt", "2\n");
    write(&one, "secrets.txt", "no\n");
    let refused = looked(&first);
    assert!(!refused.passed());
    assert!(refused.checks[0].output.contains("secrets.txt"));

    std::fs::remove_file(Path::new(&one).join("secrets.txt")).expect("removed");
    assert!(looked(&first).passed());
    assert_eq!(git::merge(&first, "first"), Ok(Merged::Yes));

    write(&two, "src/price.txt", "3\n");
    assert!(looked(&second).passed());
    assert_eq!(
        git::merge(&second, "second"),
        Ok(Merged::Conflict(vec!["src/price.txt".into()]))
    );
    let marked = std::fs::read_to_string(Path::new(&two).join("src/price.txt")).expect("read");
    assert!(marked.contains("<<<<<<<"));

    assert!(
        !looked(&second).passed(),
        "conflict markers are not committed"
    );
    write(&two, "src/price.txt", "5\n");
    let resolved = looked(&second);
    assert!(resolved.passed());
    assert_eq!(resolved.changed, ["src/price.txt"]);
    assert_eq!(git::merge(&second, "second"), Ok(Merged::Yes));

    // The person's own checkout is as it was.
    assert_eq!(git_in(&repo, &["rev-parse", "HEAD"]), start);
    assert_eq!(git_in(&repo, &["status", "--porcelain"]), "");
    assert_eq!(
        git_in(&repo, &["show", &format!("{branch}:src/price.txt")]),
        "5"
    );
}

const PROJECT: &str = r"C:\dawsha-test-projects\shop";

fn a_run(id: &str, tasks: &[&str]) -> Run {
    let claude = Agent {
        kind: "claude".into(),
        model: None,
    };
    let setup = Setup {
        project: PROJECT.into(),
        goal: format!("Goal of {id}"),
        planner: claude.clone(),
        small: claude.clone(),
        hard: claude,
        checks: Vec::new(),
        when: When::Now,
        ask: true,
    };
    let run = flow::new_run(&setup, id, "dawsha/goal", 1).expect("a run");
    let drafts: Vec<Draft> = tasks
        .iter()
        .map(|task| Draft {
            id: (*task).into(),
            title: format!("{id} {task}"),
            goal: "It is there".into(),
            may_change: vec![(*task).into()],
            reads: Vec::new(),
            needs: Vec::new(),
            size: Size::Normal,
        })
        .collect();
    plan::set(&run, &drafts).expect("a plan")
}

fn open_pane(app: &mut App, session: u64) {
    let id = SessionId(session);
    let mut lines = vec!["ready".to_string(), "> ".to_string()];
    lines.resize(24, String::new());
    for message in [
        Message::Info {
            session: id,
            command: "claude".into(),
        },
        Message::Started {
            session: id,
            pid: 1,
            cwd: PROJECT.into(),
            started_at: 7,
        },
        Message::PaneToken {
            session: id,
            token: PaneToken::new([session as u8; 32]),
        },
        Message::Snapshot(Snapshot {
            session: id,
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 24,
            lines,
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    ] {
        let _ = apply(app, message);
    }
}

fn ask(app: &mut App, pane: u64, tool: &str, arguments: Value) -> Value {
    let (sender, receiver) = mpsc::channel::<Reply>();
    let request = Request {
        args: vec!["orch".into(), tool.into(), arguments.to_string()],
        cwd: PROJECT.into(),
        tty: Some(false),
        pane: Some(PaneCredential {
            id: pane.to_string(),
            token: PaneToken::new([pane as u8; 32]).hex(),
        }),
    };
    let _task = handle(app, request, sender);
    let reply = receiver.try_recv().expect("a reply");
    serde_json::from_str(&reply.out).expect("JSON")
}

#[test]
fn a_worker_has_no_orchestrator_tools_and_sees_only_its_own_run() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.orchestrator.open(temp("tools"));
    app.orchestrator.put(a_run("mine", &["a"]).into());
    app.orchestrator.put(a_run("theirs", &["b"]).into());
    for session in 1..=3 {
        open_pane(&mut app, session);
    }
    app.orchestrator.bind(SessionId(1), "mine", None);
    app.orchestrator.bind(SessionId(2), "mine", Some("a"));

    let plan = json!({ "tasks": [{ "id": "c", "title": "C", "goal": "g", "may_change": ["c"] }] });
    for tool in [
        "plan_set",
        "task_start",
        "task_accept",
        "rule_add",
        "answer",
    ] {
        assert_eq!(
            ask(&mut app, 2, tool, plan.clone())["ok"],
            json!(false),
            "{tool}"
        );
    }
    let seen = ask(&mut app, 2, "work_get", json!({})).to_string();
    assert!(seen.contains("mine a"));
    assert!(!seen.contains("theirs"));
    assert_eq!(ask(&mut app, 3, "work_get", json!({}))["ok"], json!(false));

    // The plan of the Orchestrator starts nothing: the person has not agreed.
    assert_eq!(ask(&mut app, 1, "plan_set", plan)["ok"], json!(true));
    let run = app.orchestrator.run("mine").expect("the run");
    assert_eq!(run.state, RunState::NeedsApproval);
    assert!(run.tasks.iter().all(|t| t.state == TaskState::Waiting));
}

#[test]
fn after_a_restart_work_without_its_session_is_stopped_and_a_damaged_file_is_kept() {
    let folder = temp("restart");
    let approved = flow::approve(&a_run("r1", &["a"]), false, 2).expect("approved");
    let working = flow::in_session(&flow::claim(&approved, "a", 3), "a", "99:1");
    Store::new(folder.clone()).save(&working).expect("saved");
    std::fs::write(folder.join("run-broken.json"), "{").expect("written");

    let mut app = App::new(None, String::new(), Settings::default());
    let problems = app.orchestrator.open(folder.clone());
    assert_eq!(problems.len(), 1);
    assert!(std::fs::read_dir(&folder)
        .expect("listed")
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().contains("damaged")));

    let start = Instant::now();
    let _ = tick(&mut app, start);
    let _ = tick(&mut app, start + Duration::from_secs(20));
    let run = app.orchestrator.run("r1").expect("the run");
    assert_eq!(
        run.task("a").map(|t| t.state.clone()),
        Some(TaskState::Stopped)
    );
}

/// A run at work: the Orchestrator in pane 1, its task `a` in pane 2.
fn at_work(name: &str, change: impl Fn(&Run) -> Run) -> App {
    let approved = flow::approve(&a_run("r1", &["a"]), false, 2).expect("approved");
    let working = flow::in_session(&flow::claim(&approved, "a", 3), "a", "2:7");
    let run = Run {
        session: Some("1:7".into()),
        ..change(&working)
    };
    let mut app = App::new(None, String::new(), Settings::default());
    app.orchestrator.open(temp(name));
    app.orchestrator.put(run.into());
    open_pane(&mut app, 1);
    open_pane(&mut app, 2);
    app
}

fn state_of(app: &App) -> (TaskState, u32) {
    let run = app.orchestrator.run("r1").expect("the run");
    let task = run.task("a").expect("the task");
    (task.state.clone(), task.attempts)
}

#[test]
fn a_worker_that_rests_without_having_done_anything_is_not_done() {
    let mut app = at_work("rests", Run::clone);
    let start = Instant::now();
    // Never seen working: reminded after a while, then taken as finished.
    for seconds in [0, 20, 150, 250, 600] {
        let _ = tick(&mut app, start + Duration::from_secs(seconds));
    }
    assert_eq!(state_of(&app), (TaskState::Checking, 1));

    let looked = Inspected {
        changed: Vec::new(),
        checks: Vec::new(),
        rewritten: None,
    };
    let message = OrchestratorMsg::Inspected("r1".into(), "a".into(), Ok(looked));
    let _ = update(&mut app, Msg::Orchestrator(message));
    assert_eq!(state_of(&app), (TaskState::Working, 2));
}

#[test]
fn a_question_the_orchestrator_leaves_unanswered_goes_to_the_person() {
    let mut app = at_work("unanswered", |run| {
        let asked = Asked {
            task: Some("a"),
            text: "Which way?",
            ..Asked::default()
        };
        questions::ask(run, &asked, 1).expect("asked").0
    });
    let start = Instant::now();
    let _ = tick(&mut app, start);
    let _ = tick(&mut app, start + Duration::from_secs(20));
    let run = app.orchestrator.run("r1").expect("the run");
    assert!(run.asks_person().is_some());
}

#[test]
fn a_check_a_task_rewrote_does_not_run_by_itself() {
    let root = temp("rewritten");
    let repo = repository(&root);
    let project = repo.to_string_lossy().into_owned();
    let manifest = |script: &str| {
        format!(r#"{{"packageManager":"npm@10.0.0","scripts":{{"test":"{script}"}}}}"#)
    };
    write(&project, "package.json", &manifest("echo ok"));
    git_in(&repo, &["add", "-A"]);
    git_in(&repo, &["commit", "-q", "-m", "a check"]);
    let (branch, _) = git::reserve(&project, "dawsha/check").expect("a branch");
    let place = TaskPlace {
        project: project.clone(),
        collect: root.join("collect"),
        run_branch: branch.clone(),
        task: "a".into(),
        held: None,
    };
    let (worktree, own) = git::task_worktree(&place).expect("a worktree");
    write(&worktree, "package.json", &manifest("node steal.js"));
    let mut input = Look {
        project,
        worktree: worktree.clone(),
        branch: own,
        run_branch: branch,
        may_change: vec!["package.json".into()],
        checks: vec!["npm run test".into()],
        saved: Vec::new(),
        message: "a".into(),
        agreed: Vec::new(),
        refused: Vec::new(),
    };
    let looked = look(&input).expect("looked at");
    assert!(!looked.passed());
    let rewritten = looked.rewritten.expect("the person is asked");
    assert_eq!(rewritten.files, ["package.json"]);
    assert!(looked.checks[0].output.contains("was not run"));

    input.refused = vec![rewritten.digest];
    let refused = look(&input).expect("looked at");
    assert!(!refused.passed());
    assert!(refused.rewritten.is_none());
    let dirty = git_in(Path::new(&worktree), &["status", "--porcelain"]);
    assert!(dirty.contains("package.json"), "nothing was committed");
}
