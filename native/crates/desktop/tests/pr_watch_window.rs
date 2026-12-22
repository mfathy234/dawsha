//! Window-message tests for the pull request watch controls using an in-memory worker.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::pr_watch::WatchCommand;
use dawsha_desktop::pr_watch_ui::{header_actions, PrWatchMsg, TidyAsk};
use dawsha_desktop::settings::{self, Settings};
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

#[test]
fn refresh_reaches_the_worker_and_tidy_is_confirmed_and_persisted_by_folder() {
    let folder = temporary_folder();
    let settings = Settings {
        folder: Some(folder.to_string_lossy().into_owned()),
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    let (worker, commands) = dawsha_desktop::pr_watch::WatchWorker::channel();
    app.pr_watch.worker = Some(worker);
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
    app.panes.push(pane);
    app.pr_watch.states.insert("1".into(), watched_pr());

    let actions = header_actions("1", &folder.to_string_lossy(), Some(&watched_pr()), false);
    assert!(actions.iter().any(|(label, message)| {
        label == "Refresh" && *message == PrWatchMsg::Refresh("1".into())
    }));
    assert!(actions.iter().any(|(label, message)| {
        label == "Tidy up after a merge" && *message == PrWatchMsg::AskTidy("1".into())
    }));
    drop(app::update(
        &mut app,
        Msg::PrWatch(PrWatchMsg::Refresh("1".into())),
    ));
    assert_eq!(
        commands.try_recv().expect("receive fake refresh command"),
        WatchCommand::Refresh("1".into())
    );

    drop(app::update(
        &mut app,
        Msg::PrWatch(PrWatchMsg::AskTidy("1".into())),
    ));
    assert_eq!(
        app.pr_watch.tidy_ask,
        Some(TidyAsk {
            key: "1".into(),
            folder: folder.to_string_lossy().into_owned(),
            number: 42,
            title: "Review the board".into(),
        })
    );
    drop(app::update(&mut app, Msg::PrWatch(PrWatchMsg::ConfirmTidy)));
    assert!(app
        .settings
        .tidy_up
        .contains(&folder.to_string_lossy().into_owned()));
    let (loaded, warnings) = settings::parse(&settings::to_json(&app.settings));
    assert!(warnings.is_empty());
    assert!(loaded
        .tidy_up
        .contains(&folder.to_string_lossy().into_owned()));
    drop(app::update(
        &mut app,
        Msg::PrWatch(PrWatchMsg::TidyFinished {
            key: "1".into(),
            number: 42,
            result: Ok(true),
        }),
    ));
    assert!(app.panes.is_empty());
    fs::remove_dir_all(folder).expect("remove isolated PR watch folder");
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
    let result = dawsha_desktop::delivery_load::tidy_pr_worktree(
        &folder.to_string_lossy(),
        &[],
        "feature/board",
        "abc123",
        true,
    )
    .expect("check the temporary repository's worktrees");
    assert!(!result, "a main checkout must not be treated as a worktree");
    assert!(
        folder.is_dir(),
        "the main project folder must remain in place"
    );
    fs::remove_dir_all(folder).expect("remove isolated PR watch folder");
}
