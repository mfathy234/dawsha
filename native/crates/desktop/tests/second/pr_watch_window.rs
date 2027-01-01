//! Window-message tests for the pull request watch controls using an in-memory worker.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::pr_tidy;
use dawsha_desktop::pr_watch_ui::PrWatchMsg;
use dawsha_desktop::settings::Settings;
use dawsha_devops::transport::{CliCall, CliRunner};
use dawsha_devops::watch::WatchState;
use dawsha_supervisor::pane_env::Launch;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(1);

fn temporary_folder() -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "dawsha-pr-watch-{}-{}",
        std::process::id(),
        NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&folder).expect("create isolated PR watch folder");
    folder
}

fn watched_pr() -> WatchState {
    WatchState {
        provider: Some("github".into()),
        pipeline: Some("passed".into()),
        number: 42,
        title: "Review the board".into(),
        url: "https://github.com/example/repo/pull/42".into(),
        closed_at: None,
        state: "OPEN".into(),
        is_draft: false,
        head_sha: "abc123".into(),
        head_ref: "feature/board".into(),
        base_ref: "main".into(),
        merge_state: "CLEAN".into(),
        review_decision: "APPROVED".into(),
        phase: "ready".into(),
        failed: Vec::new(),
        failed_count: 0,
        pending: 0,
        passed: 1,
    }
}

fn session_app(folder: &std::path::Path, project: &std::path::Path) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    let mut pane = Pane::new(
        Snapshot {
            session: SessionId(1),
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 1,
            lines: vec![String::new()],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        },
        Kind::Claude,
    );
    pane.launch = Some(Launch {
        pid: 1,
        started_at: 1,
        cwd: folder.to_string_lossy().into_owned(),
    });
    pane.agent_session = Some("saved-session".into());
    app.panes.push(pane);
    send(
        &mut app,
        PrWatchMsg::Rooted {
            folder: folder.to_string_lossy().into_owned(),
            project: dawsha_desktop::recent::clean(&project.to_string_lossy()),
        },
    );
    app
}

fn send(app: &mut App, message: PrWatchMsg) {
    drop(app::update(app, Msg::PrWatch(message)));
}

fn git(folder: &std::path::Path, args: &[&str]) {
    let done = std::process::Command::new("git")
        .args(args)
        .current_dir(folder)
        .output()
        .expect("run git");
    assert!(done.status.success(), "git {args:?} failed");
}

fn repository_with_worktree() -> (std::path::PathBuf, std::path::PathBuf, String) {
    let base = temporary_folder();
    let main = base.join("main");
    let tree = base.join("tree");
    fs::create_dir_all(&main).expect("main folder");
    git(&main, &["init", "--quiet"]);
    git(&main, &["config", "user.email", "test@example.test"]);
    git(&main, &["config", "user.name", "Test"]);
    fs::write(main.join("file.txt"), "one").expect("write file");
    git(&main, &["add", "."]);
    git(&main, &["commit", "--quiet", "-m", "one"]);
    let tree_text = tree.to_string_lossy().into_owned();
    git(
        &main,
        &["worktree", "add", "--quiet", "-b", "feature", &tree_text],
    );
    let head = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&main)
        .output()
        .expect("read head");
    let head = String::from_utf8_lossy(&head.stdout).trim().to_string();
    (main, tree, head)
}

fn merged(head: &str) -> WatchState {
    WatchState {
        state: "MERGED".into(),
        phase: "merged".into(),
        head_sha: head.into(),
        ..watched_pr()
    }
}

#[test]
fn a_tidy_removes_nothing_until_the_sessions_process_has_exited() {
    let (main, tree, head) = repository_with_worktree();
    let mut app = session_app(&tree, &main);
    let key = dawsha_desktop::recent::clean(&main.to_string_lossy()).expect("key");
    app.settings.tidy_up.insert(key);
    app.pr_watch.states.insert("1".into(), merged(&head));
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("cmd", &["/c", "pause"])
    } else {
        ("/bin/cat", &[])
    };
    let mut child = std::process::Command::new(program)
        .args(args)
        .current_dir(&tree)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("start a harmless process in the worktree");

    send(&mut app, PrWatchMsg::Due);
    let plan = pr_tidy::check(&tree.to_string_lossy(), &head, true).expect("clean worktree");
    assert!(plan.worktree.is_some());
    send(
        &mut app,
        PrWatchMsg::TidyChecked {
            key: "1".into(),
            number: 42,
            result: Ok(plan.clone()),
        },
    );
    send(&mut app, PrWatchMsg::Due);
    assert!(app.unsent.contains(&Message::Kill {
        session: SessionId(1)
    }));
    assert_eq!(app.panes.len(), 1, "the pane stays until its process exits");
    assert!(tree.join("file.txt").is_file());
    let running = child.try_wait().expect("look at the process").is_none();
    assert!(running, "it ran the whole time");

    child.kill().expect("end the process");
    child.wait().expect("wait for the process");
    dawsha_desktop::app::apply(
        &mut app,
        Message::Exit {
            session: SessionId(1),
            code: Some(1),
        },
    );
    send(&mut app, PrWatchMsg::Due);
    assert!(app.panes.is_empty());
    assert_eq!(
        app.settings
            .tidy_notes
            .get("saved-session")
            .map(String::as_str),
        Some("Merged as PR #42")
    );
    pr_tidy::remove(&plan).expect("remove the worktree");
    assert!(!tree.exists());
    fs::remove_dir_all(main.parent().expect("base")).expect("remove test folder");
}

#[test]
fn a_tidy_keeps_the_session_when_the_window_says_so_and_tries_only_once() {
    let (main, tree, head) = repository_with_worktree();
    let key = dawsha_desktop::recent::clean(&main.to_string_lossy()).expect("key");
    let plan = pr_tidy::check(&tree.to_string_lossy(), &head, true).expect("clean worktree");
    for reason in ["off", "typed", "changed"] {
        let mut app = session_app(&tree, &main);
        app.settings.tidy_up.insert(key.clone());
        app.pr_watch.states.insert("1".into(), merged(&head));
        send(&mut app, PrWatchMsg::Due);
        match reason {
            "off" => app.settings.tidy_up.clear(),
            "typed" => dawsha_desktop::pr_watch_ui::note_input(
                &mut app.pr_watch.typed,
                SessionId(1),
                b"half a mess",
            ),
            _ => {
                app.pr_watch.states.insert("1".into(), watched_pr());
            }
        }
        send(
            &mut app,
            PrWatchMsg::TidyChecked {
                key: "1".into(),
                number: 42,
                result: Ok(plan.clone()),
            },
        );
        assert!(app.status.starts_with("Kept "), "{reason}: {}", app.status);
        assert!(app.unsent.is_empty(), "{reason} must not end the session");
        app.settings.tidy_up.insert(key.clone());
        app.pr_watch.typed.clear();
        app.pr_watch.states.insert("1".into(), merged(&head));
        send(&mut app, PrWatchMsg::Due);
        assert!(app.pr_watch.tidying.is_empty(), "{reason}: tried twice");
    }
    fs::remove_dir_all(main.parent().expect("base")).expect("remove test folder");
}

#[test]
fn a_tidy_keeps_a_worktree_with_unsaved_edits_or_another_session() {
    let (main, tree, head) = repository_with_worktree();
    let key = dawsha_desktop::recent::clean(&main.to_string_lossy()).expect("key");
    let plan = pr_tidy::check(&tree.to_string_lossy(), &head, true).expect("clean worktree");
    let held = plan.worktree.clone().expect("a linked worktree");
    for (reason, said) in [
        ("edits", "unsaved edits"),
        ("session", "another session is using its worktree"),
    ] {
        let mut app = session_app(&tree, &main);
        app.settings.tidy_up.insert(key.clone());
        app.pr_watch.states.insert("1".into(), merged(&head));
        send(&mut app, PrWatchMsg::Due);
        if reason == "edits" {
            let mut document =
                dawsha_desktop::app::files::editor::EditorDocument::from_bytes(b"one", "file.txt")
                    .expect("text loads");
            document.editor.insert_text("!").expect("text edits");
            app.files.set_folder(Some(held.clone()));
            app.files.editors.insert("file.txt".into(), document);
        } else {
            let below = std::path::Path::new(&held).join("src");
            let mut other = session_app(&below, &main).panes.remove(0);
            other.snapshot.session = SessionId(2);
            app.panes.push(other);
        }
        send(
            &mut app,
            PrWatchMsg::TidyChecked {
                key: "1".into(),
                number: 42,
                result: Ok(plan.clone()),
            },
        );
        assert!(app.status.contains(said), "{reason}: {}", app.status);
        assert!(app.unsent.is_empty(), "{reason} must not end the session");
    }
    fs::remove_dir_all(main.parent().expect("base")).expect("remove test folder");
}

#[test]
fn a_pull_request_not_seen_open_needs_the_checkout_on_its_last_commit() {
    let (main, tree, head) = repository_with_worktree();
    fs::write(tree.join("file.txt"), "two").expect("write file");
    git(&tree, &["commit", "--quiet", "-am", "two"]);
    let error = pr_tidy::check(&tree.to_string_lossy(), &head, true).expect_err("kept");
    assert!(error.contains("commit"), "{error}");
    assert!(tree.join("file.txt").is_file());
    fs::remove_dir_all(main.parent().expect("base")).expect("remove test folder");
}

#[test]
fn tidy_checks_a_real_temporary_git_checkout_without_removing_the_main_folder() {
    let folder = temporary_folder();
    let init = dawsha_devops::real::RealCli.run(&CliCall {
        cwd: &folder.to_string_lossy(),
        program: "git",
        args: &["init".into(), "--quiet".into()],
        env: &[],
        stdin: None,
        timeout_ms: 10_000,
    });
    assert!(init.ok, "git init failed in the temporary repository");
    fs::write(folder.join("file.txt"), "one").expect("write file");
    git(&folder, &["add", "."]);
    git(
        &folder,
        &[
            "-c",
            "user.email=test@example.test",
            "-c",
            "user.name=Test",
            "commit",
            "--quiet",
            "-m",
            "one",
        ],
    );
    let plan = pr_tidy::check(&folder.to_string_lossy(), "abc123", true)
        .expect("check the temporary repository");
    assert_eq!(plan.worktree, None, "a main checkout is not a worktree");
    assert!(
        folder.is_dir(),
        "the main project folder must remain in place"
    );
    fs::remove_dir_all(folder).expect("remove isolated PR watch folder");
}
