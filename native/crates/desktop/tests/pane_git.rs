//! Covers asynchronous Git branch chips in the session pane header.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Msg, PaneGitStatus};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;
use dawsha_supervisor::pane_env::Launch;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("dawsha-pane-git-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("temporary repository should be created");
    git(&path, &["init", "-q"]);
    git(&path, &["config", "user.name", "Test User"]);
    git(&path, &["config", "user.email", "test@example.invalid"]);
    fs::write(path.join("tracked.txt"), "baseline\n").expect("tracked file should be written");
    git(&path, &["add", "tracked.txt"]);
    git(&path, &["commit", "-q", "-m", "baseline"]);
    fs::write(path.join("tracked.txt"), "changed\n").expect("working change should be written");
    path
}

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(folder)
        .output()
        .expect("Git should run in the temporary repository");
    assert!(output.status.success(), "Git setup command should succeed");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn pane_header_receives_current_branch_and_sync_counts_from_a_folder_tagged_result() {
    let folder = repo("header");
    let folder_text = folder.to_string_lossy().into_owned();
    let status = dawsha_git::repo_status(&folder_text).expect("real Git status should load");
    assert_eq!(status.info.files.len(), 1);
    let snapshot = Snapshot {
        session: SessionId(81),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 2,
        lines: vec![String::new(), String::new()],
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    let mut pane = Pane::new(snapshot, Kind::Shell);
    pane.launch = Some(Launch {
        pid: 0,
        started_at: 0,
        cwd: folder_text.clone(),
    });
    let mut window = App::new(None, String::new(), Settings::default());
    window.panes.push(pane);

    window.panes[0].launch.as_mut().expect("launch is set").cwd = "switched-folder".into();
    let _task = app::update(
        &mut window,
        Msg::PaneGitStatusDone(folder_text.clone(), PaneGitStatus::Ready(status.clone())),
    );
    assert!(
        !window.pane_git_status.contains_key(&folder_text),
        "late answers for a switched pane are ignored"
    );

    window.panes[0].launch.as_mut().expect("launch is set").cwd = folder_text.clone();
    let _task = app::update(
        &mut window,
        Msg::PaneGitStatusDone(folder_text.clone(), PaneGitStatus::Ready(status)),
    );
    let root = window
        .pane_git_roots
        .get(&folder_text)
        .expect("pane folder resolves to a repository root");
    let pane_status = window
        .pane_git_status
        .get(root)
        .and_then(|result| match result {
            PaneGitStatus::Ready(status) => Some(status),
            _ => None,
        })
        .expect("current pane Git status should be cached");
    assert!(pane_status.info.branch.is_some());
    assert_eq!(pane_status.info.files.len(), 1);
    let _view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
    drop(_view);
    let _task = app::update(&mut window, Msg::OpenPaneGit(0));
    assert_eq!(window.layout, dawsha_desktop::app::Layout::Files);
    assert_eq!(
        window.files.mode,
        dawsha_desktop::files_ui::FilesMode::SourceControl
    );
    assert_eq!(window.files.folder.as_deref(), Some(folder_text.as_str()));
    let _scm_view = dawsha_desktop::view::view(&window, iced::window::Id::unique());
}

#[test]
fn pane_git_polling_does_not_start_while_the_window_is_hidden() {
    let folder =
        std::env::temp_dir().join(format!("dawsha-pane-git-hidden-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("hidden-window fixture folder creates");
    let snapshot = Snapshot {
        session: SessionId(82),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 2,
        lines: vec![String::new(), String::new()],
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    let mut pane = Pane::new(snapshot, Kind::Shell);
    pane.launch = Some(Launch {
        pid: 0,
        started_at: 0,
        cwd: folder.to_string_lossy().into_owned(),
    });
    let mut window = App::new(None, String::new(), Settings::default());
    window.panes.push(pane);
    window.window_visible = false;
    let _task = app::update(&mut window, Msg::Tick);
    assert!(window.pane_git_loading.is_empty());
    assert!(window.pane_git_status.is_empty());
    assert!(window.pane_git_due.is_none());
    fs::remove_dir_all(folder).expect("hidden-window fixture folder cleans up");
}

#[test]
fn pane_status_is_cached_by_repository_root_for_nested_pane_folders() {
    let folder = repo("shared-root");
    let nested = folder.join("nested");
    fs::create_dir_all(&nested).expect("nested folder creates");
    let root_text = folder.to_string_lossy().into_owned();
    let nested_text = nested.to_string_lossy().into_owned();
    let status = PaneGitStatus::Ready(
        dawsha_git::repo_status_typed(&root_text).expect("repository status reads"),
    );
    let repository_root = match &status {
        PaneGitStatus::Ready(status) => status.root.clone(),
        PaneGitStatus::NotRepository | PaneGitStatus::Failed(_) => {
            panic!("temporary repository status should be ready")
        }
    };
    let snapshot = |session| Snapshot {
        session: SessionId(session),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 2,
        lines: vec![String::new(), String::new()],
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    let mut window = App::new(None, String::new(), Settings::default());
    for (session, cwd) in [(84, root_text.clone()), (85, nested_text.clone())] {
        let mut pane = Pane::new(snapshot(session), Kind::Shell);
        pane.launch = Some(Launch {
            pid: 0,
            started_at: 0,
            cwd,
        });
        window.panes.push(pane);
    }
    let _task = app::update(
        &mut window,
        Msg::PaneGitStatusDone(root_text.clone(), status.clone()),
    );
    let _task = app::update(
        &mut window,
        Msg::PaneGitStatusDone(nested_text.clone(), status),
    );

    let _task = app::update(&mut window, Msg::Tick);

    assert_eq!(
        window.pane_git_roots.get(&root_text),
        Some(&repository_root)
    );
    assert_eq!(
        window.pane_git_roots.get(&nested_text),
        Some(&repository_root)
    );
    assert_eq!(window.pane_git_status.len(), 1);
    assert!(window.pane_git_loading.is_empty());
}

#[test]
fn repository_status_reports_a_typed_not_repository_result_for_a_real_folder() {
    let folder = std::env::temp_dir().join(format!(
        "dawsha-pane-git-not-repository-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("temporary non-repository folder creates");

    assert_eq!(
        dawsha_git::repo_status_typed(&folder.to_string_lossy()),
        Err(dawsha_git::RepoStatusError::NotRepository)
    );
}

#[test]
fn session_baseline_is_attached_to_the_pane_and_shown_for_its_folder() {
    let folder = repo("baseline");
    let folder_text = folder.to_string_lossy().into_owned();
    let baseline = dawsha_git::session_baseline(&folder_text).expect("baseline reads real Git");
    let snapshot = Snapshot {
        session: SessionId(83),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 2,
        lines: vec![String::new(), String::new()],
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    let mut pane = Pane::new(snapshot, Kind::Shell);
    pane.launch = Some(Launch {
        pid: 0,
        started_at: 0,
        cwd: folder_text.clone(),
    });
    let mut window = App::new(None, String::new(), Settings::default());
    window.panes.push(pane);
    window.files.set_folder(Some(folder_text.clone()));
    let _task = dawsha_desktop::app::files::scm::session_baseline_loaded(
        &mut window,
        SessionId(83),
        0,
        folder_text,
        Ok(baseline.clone()),
    );
    assert_eq!(window.panes[0].baseline, Some(baseline));
    assert_eq!(window.files.scm.baseline_session, Some((SessionId(83), 0)));
}

#[test]
fn restarting_a_numbered_session_uses_a_distinct_baseline_key() {
    assert_ne!(
        dawsha_desktop::app::files::scm::baseline_key(SessionId(1), 1_700_000_000_000),
        dawsha_desktop::app::files::scm::baseline_key(SessionId(1), 1_700_000_100_000)
    );
}

#[test]
fn a_pane_without_a_baseline_clears_the_previous_session_list() {
    let folder = repo("missing-baseline");
    let folder_text = folder.to_string_lossy().into_owned();
    let mut pane = Pane::new(
        Snapshot {
            session: SessionId(86),
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 2,
            lines: vec![String::new(), String::new()],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        },
        Kind::Shell,
    );
    pane.launch = Some(Launch {
        pid: 0,
        started_at: 10,
        cwd: folder_text.clone(),
    });
    let mut window = App::new(None, String::new(), Settings::default());
    window.panes.push(pane);
    window.files.set_folder(Some(folder_text.clone()));
    window.layout = dawsha_desktop::app::Layout::Files;
    window.files.scm.baseline =
        Some(dawsha_git::session_baseline(&folder_text).expect("previous baseline reads"));
    window.files.scm.baseline_session = Some((SessionId(1), 1));
    window.files.scm.since_status =
        Some(dawsha_git::repo_status(&folder_text).expect("previous status reads"));

    let _task = app::update(&mut window, Msg::Tick);

    assert!(window.files.scm.baseline.is_none());
    assert!(window.files.scm.since_status.is_none());
}

#[test]
fn one_slow_git_reader_does_not_hold_up_another_folder() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("test runtime builds");
    runtime.block_on(async {
        let slow = tokio::spawn(dawsha_desktop::app::git_status::read_on_worker(|| {
            std::thread::sleep(std::time::Duration::from_millis(300));
            "slow"
        }));
        let started = std::time::Instant::now();
        let fast = dawsha_desktop::app::git_status::read_on_worker(|| "fast")
            .await
            .expect("fast fake reader completes");
        assert_eq!(fast, "fast");
        assert!(started.elapsed() < std::time::Duration::from_millis(200));
        assert_eq!(
            slow.await
                .expect("slow worker task joins")
                .expect("slow reader completes"),
            "slow"
        );
    });
}
