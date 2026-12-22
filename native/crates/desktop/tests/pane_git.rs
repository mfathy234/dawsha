//! Covers asynchronous Git branch chips in the session pane header.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;
use dawsha_supervisor::pane_env::Launch;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    let path = std::env::temp_dir().join(format!("dawsha-pane-git-{}", std::process::id()));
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
    let folder = repo();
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
        Msg::PaneGitStatusDone(vec![(folder_text.clone(), Ok(status.clone()))]),
    );
    assert!(
        !window.pane_git_status.contains_key(&folder_text),
        "late answers for a switched pane are ignored"
    );

    window.panes[0].launch.as_mut().expect("launch is set").cwd = folder_text.clone();
    let _task = app::update(
        &mut window,
        Msg::PaneGitStatusDone(vec![(folder_text.clone(), Ok(status))]),
    );
    let pane_status = window
        .pane_git_status
        .get(&folder_text)
        .and_then(|result| result.as_ref().ok())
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
