//! The Orchestrator in the window: who may use its tools, what a task's work must pass before it is merged, and what a
//! restart brings back. Temporary repositories and pretended sessions only.

use dawsha_cli::{PaneCredential, Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::orchestrator::finish::{look, Inspected, Look};
use dawsha_desktop::app::orchestrator::git::{self, Merged, TaskPlace};
use dawsha_desktop::app::orchestrator::launch::Prepared;
use dawsha_desktop::app::orchestrator::{tick, OrchestratorMsg};
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::cli::handle;
use dawsha_desktop::mcp_attach::McpEntry;
use dawsha_desktop::remote::{answer, RemoteEnvelope, RemoteReply, RemoteRequest};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::system_words::on;
use dawsha_orchestrator::moves::Moved;
use dawsha_orchestrator::plan::Draft;
use dawsha_orchestrator::questions::{self, Asked};
use dawsha_orchestrator::store::Store;
use dawsha_orchestrator::{flow, plan, Action, Agent, Run, RunState, Setup, Size, TaskState, When};
use iced::keyboard::{key, Event, Key, Location, Modifiers};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub(super) fn temp(name: &str) -> PathBuf {
    let folder = std::env::temp_dir()
        .join(format!("dawsha-orchestrator-{}", std::process::id()))
        .join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

pub(super) fn git_in(folder: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .expect("git");
    assert!(out.status.success(), "{args:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub(super) fn write(folder: &str, file: &str, text: &str) {
    let path = Path::new(folder).join(file);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("folders");
    std::fs::write(path, text).expect("a file");
}

pub(super) fn repository(root: &Path) -> PathBuf {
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

pub(super) const PROJECT: &str = r"C:\dawsha-test-projects\shop";

pub(super) fn a_run(id: &str, tasks: &[&str]) -> Run {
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
        steps: Default::default(),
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

pub(super) fn open_pane(app: &mut App, session: u64) {
    open_pane_showing(app, session, &["ready", "> "]);
}

fn open_pane_showing(app: &mut App, session: u64, rows: &[&str]) {
    let id = SessionId(session);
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
    ] {
        let _ = apply(app, message);
    }
    show(app, session, 0, rows);
}

fn show(app: &mut App, session: u64, seq: u64, rows: &[&str]) {
    let mut lines: Vec<String> = rows.iter().map(|row| row.to_string()).collect();
    lines.resize(24, String::new());
    let screen = Snapshot {
        session: SessionId(session),
        generation: 1,
        seq,
        cols: 80,
        rows: 24,
        lines,
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    let _ = apply(app, Message::Snapshot(screen));
}

pub(super) fn ask(app: &mut App, pane: u64, tool: &str, arguments: Value) -> Value {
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

#[test]
fn a_paused_run_keeps_its_folders_out_of_the_cleanup() {
    let held = |state: RunState| {
        let app = at_work("folders", |run| {
            let mut run = run.clone();
            run.tasks[0].worktree = Some(r"C:\dawsha-test-projects\shop-preset-1".into());
            Run { state, ..run }
        });
        app.orchestrator.folders()
    };
    let paused = held(RunState::Paused);
    assert_eq!(paused[0], r"C:\dawsha-test-projects\shop-preset-1");
    assert!(paused[1].ends_with("r1"), "where its work is collected");
    assert!(held(RunState::Stopped).is_empty(), "a run that is over");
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
fn the_orchestrator_hears_of_finished_work_while_another_pane_is_in_front() {
    let mut app = at_work("hears", |run| {
        flow::report(run, "a", &[], Some("Done."), true, 4).expect("reported")
    });
    let start = Instant::now();
    let _ = tick(&mut app, start);
    let _ = tick(&mut app, start + Duration::from_secs(20));
    let _ = update(&mut app, Msg::Focus(1));
    let looked = Inspected {
        changed: vec!["src/a.rs".into()],
        checks: Vec::new(),
        rewritten: None,
    };
    let message = OrchestratorMsg::Inspected("r1".into(), "a".into(), Ok(looked));
    let _ = update(&mut app, Msg::Orchestrator(message));
    let chat = app.chat.of(SessionId(1)).expect("the Orchestrator's chat");
    assert!(chat.compose.pending[0].text.contains("passed its checks"));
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

#[test]
fn a_phone_may_refuse_more_files_but_not_grant_them() {
    let files = ["web".to_string()];
    let mut app = at_work("phone", |run| {
        let asked = Asked {
            task: Some("a"),
            text: "May I?",
            files: &files,
            ..Asked::default()
        };
        questions::ask(run, &asked, 1).expect("asked").0
    });
    app.remote_permissions.set(dawsha_remote::Capabilities {
        answers: true,
        ..Default::default()
    });
    let mut ask = |text: &str, allowed: Option<bool>| {
        let (reply, receiver) = mpsc::channel::<Result<RemoteReply, String>>();
        let request = json!({ "run": "r1", "question": "q1", "answer": text, "allowed": allowed });
        let envelope = RemoteEnvelope {
            request: RemoteRequest::AnswerQuestion { request },
            deadline: Instant::now() + Duration::from_secs(30),
            reply,
        };
        answer(&mut app, envelope);
        let answered = receiver.try_recv().expect("a reply");
        let task = app.orchestrator.run("r1").and_then(|run| run.task("a"));
        (answered.err(), task.expect("the task").may_change.clone())
    };
    for (text, allowed) in [("Yes", Some(true)), ("Yes", None), ("No", Some(true))] {
        let (refused, may_change) = ask(text, allowed);
        let words = on(
            "Answer this one on your PC.",
            "Answer this one on your Mac.",
        );
        assert_eq!(refused.as_deref(), Some(words));
        assert_eq!(may_change, ["a"]);
    }
    let (refused, may_change) = ask("No", Some(false));
    assert_eq!((refused, may_change), (None, vec!["a".to_string()]));
}

pub(super) fn act(app: &mut App, action: Action) {
    let message = OrchestratorMsg::Do(action);
    let _ = update(app, Msg::Orchestrator(message));
}

/// A run just agreed to, with the start of its one task under way. There is no supervisor, so what would be sent to it
/// stays in `unsent`.
fn starting(name: &str) -> (App, u64) {
    let mut app = App::new(None, String::new(), Settings::default());
    app.orchestrator.open(temp(name));
    let entry = McpEntry {
        program: "dawsha.exe".into(),
        claude_config: "orchestrator.json".into(),
    };
    let attached = OrchestratorMsg::Attached(Ok((entry.clone(), entry)));
    let _ = update(&mut app, Msg::Orchestrator(attached));
    let run = a_run("r1", &["a"]);
    let revision = plan::revision(&run);
    app.orchestrator.put(run.into());
    act(
        &mut app,
        Action::Approve {
            run: "r1".into(),
            revision,
        },
    );
    assert_eq!(state_of(&app).0, TaskState::Working);
    // The first start this window asks for.
    (app, (1 << 62) + (1 << 60) + 1)
}

fn prepared(app: &mut App, request: u64) {
    let made = Prepared {
        reserved: None,
        worktree: Some((PROJECT.into(), "preset/a".into())),
        cwd: PROJECT.into(),
        args: Vec::new(),
    };
    let message = OrchestratorMsg::Prepared(request, Ok(made));
    let _ = update(app, Msg::Orchestrator(message));
}

fn session_arrives(app: &mut App, request: u64) {
    let session = Some(SessionId(2));
    let _ = apply(app, Message::SpawnAskResult { request, session });
    open_pane(app, 2);
    let _ = tick(app, Instant::now());
}

pub(super) fn sent(app: &App, wanted: impl Fn(&Message) -> bool) -> bool {
    app.unsent.iter().any(wanted)
}

fn enter_key() -> Event {
    let key = Key::Named(key::Named::Enter);
    Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: Some("\r".into()),
        repeat: false,
    }
}

/// The agent asks whether to trust the folder before it takes any work.
#[test]
fn answering_the_agents_own_question_does_not_hold_back_its_task() {
    let paste = |m: &Message| matches!(m, Message::PasteText { .. });
    let (mut app, request) = starting("start-trust");
    open_pane(&mut app, 1);
    prepared(&mut app, request);
    let session = Some(SessionId(2));
    let _ = apply(&mut app, Message::SpawnAskResult { request, session });
    let question = [
        " Trust this folder?",
        "",
        " Files here can run code without asking.",
        "",
        " \u{276f} No, exit",
        "   Yes, I trust this folder",
        "",
        " enter to confirm \u{b7} esc to cancel",
    ];
    open_pane_showing(&mut app, 2, &question);
    assert_eq!(app.focused, 0, "the task's pane took the person away");
    let _ = update(&mut app, Msg::Focus(1));
    let _ = tick(&mut app, Instant::now());
    assert!(!sent(&app, paste), "pasted over the question");
    let enter = |m: &Message| matches!(m, Message::Input { bytes, .. } if bytes == b"\r");
    let _ = update(&mut app, Msg::Key(enter_key()));
    assert!(sent(&app, enter), "the answer did not reach the session");
    show(&mut app, 2, 1, &["ready", "> "]);
    let _ = tick(&mut app, Instant::now());
    assert!(sent(&app, paste), "no task: {}", app.status);
}

/// A window with a run that has no plan yet, its Orchestrator's session on the way.
fn planning(name: &str) -> (App, u64) {
    let mut app = App::new(None, String::new(), Settings::default());
    app.orchestrator.open(temp(name));
    let entry = McpEntry {
        program: "dawsha.exe".into(),
        claude_config: "orchestrator.json".into(),
    };
    let attached = OrchestratorMsg::Attached(Ok((entry.clone(), entry)));
    let _ = update(&mut app, Msg::Orchestrator(attached));
    let run = Run {
        state: RunState::Planning,
        tasks: Vec::new(),
        ..a_run("r1", &["a"])
    };
    app.orchestrator.put(run.into());
    act(&mut app, Action::Resume { run: "r1".into() });
    let request = (1 << 62) + (1 << 60) + 1;
    let made = Prepared {
        reserved: None,
        worktree: None,
        cwd: PROJECT.into(),
        args: Vec::new(),
    };
    let message = OrchestratorMsg::Prepared(request, Ok(made));
    let _ = update(&mut app, Msg::Orchestrator(message));
    (app, request)
}

#[test]
fn the_orchestrators_pane_shows_its_plan_once_it_has_its_goal() {
    let (mut app, request) = planning("page");
    session_arrives(&mut app, request);
    assert!(app.orch_page_of(2).is_none(), "the terminal comes first");
    assert!(!app.orch_page_on_screen("r1"));
    let _ = tick(&mut app, Instant::now() + Duration::from_secs(20));
    assert_eq!(app.orch_page_of(2).map(|run| run.id.as_str()), Some("r1"));
    assert!(
        app.orch_page_on_screen("r1"),
        "its question is not said twice"
    );

    // Words typed before the goal was sent stay the person's, and the run waits for Carry on.
    let (mut app, request) = planning("page-typed");
    let session = Some(SessionId(2));
    let _ = apply(&mut app, Message::SpawnAskResult { request, session });
    open_pane(&mut app, 2);
    let _ = update(&mut app, Msg::Key(enter_key()));
    let _ = tick(&mut app, Instant::now());
    assert_eq!(app.orch_runs()[0].state, RunState::Paused);
}

#[test]
fn a_start_that_completes_too_late_sends_nothing_into_the_session() {
    let spawn = |m: &Message| matches!(m, Message::SpawnAsk { .. });
    let paste = |m: &Message| matches!(m, Message::PasteText { .. } | Message::Input { .. });
    let stop = || Action::StopTask {
        run: "r1".into(),
        task: "a".into(),
    };

    // In time: the session starts and gets its task.
    let (mut app, request) = starting("start");
    prepared(&mut app, request);
    session_arrives(&mut app, request);
    assert!(sent(&app, spawn), "no spawn: {}", app.status);
    assert!(
        sent(&app, paste),
        "no paste: {} {:?}",
        app.status,
        app.unsent
    );

    let (mut app, request) = starting("start-paused");
    act(&mut app, Action::Pause { run: "r1".into() });
    prepared(&mut app, request);
    assert!(!sent(&app, spawn));
    assert_eq!(state_of(&app).0, TaskState::Waiting);

    let (mut app, request) = starting("start-stopped");
    act(&mut app, stop());
    prepared(&mut app, request);
    assert!(!sent(&app, spawn));
    assert_eq!(state_of(&app).0, TaskState::Stopped);

    // Stopped while the session was on its way: it is ended as it arrives.
    let (mut app, request) = starting("start-late");
    prepared(&mut app, request);
    act(&mut app, stop());
    session_arrives(&mut app, request);
    assert!(sent(&app, |m| matches!(m, Message::Kill { .. })));
    assert!(!sent(&app, paste));
}

#[test]
fn a_replacement_without_full_access_keeps_that_on_its_pane_in_either_order() {
    for (name, pane_first) in [("capped-answer", false), ("capped-pane", true)] {
        let (mut app, request) = starting(name);
        let mut run = Run::clone(app.orchestrator.run("r1").expect("the run"));
        run.moves = vec![Moved {
            task: "a".into(),
            full: false,
            ..Moved::default()
        }];
        app.orchestrator.put(run.into());
        prepared(&mut app, request);
        if pane_first {
            open_pane(&mut app, 2);
        }
        let session = Some(SessionId(2));
        let _ = apply(&mut app, Message::SpawnAskResult { request, session });
        if !pane_first {
            open_pane(&mut app, 2);
        }
        let pane = app
            .panes
            .iter()
            .find(|p| p.snapshot.session == SessionId(2));
        assert!(pane.is_some_and(|pane| pane.capped), "{name}");
    }
}
