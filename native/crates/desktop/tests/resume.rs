//! Window messages for Resume, project checks and project shell history.

use dawsha_agents::scan::{Agent, Resumable};
use dawsha_core::message::Message;
use dawsha_desktop::app::{checked_folder, ResumeEntry};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;
use std::time::SystemTime;

#[test]
fn resuming_an_antigravity_session_starts_it_in_the_selected_project() {
    let root = std::env::temp_dir().join(format!(
        "dawsha-native-{}-resume-project",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("fixture folder is created");
    let folder = root.to_string_lossy().into_owned();
    let settings = Settings {
        folder: Some(folder.clone()),
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    app.resume_check_request = 4;
    let entry = ResumeEntry {
        folder: folder.clone(),
        session: Resumable {
            agent: Agent::Agy,
            id: "agy-session-1".into(),
            title: "Arabic session: خطة الإصدار".into(),
            modified: SystemTime::UNIX_EPOCH,
        },
    };

    let _ = update(
        &mut app,
        Msg::ResumeChecked {
            request: 4,
            entry,
            result: Ok(folder.clone()),
        },
    );

    assert!(matches!(
        app.unsent.as_slice(),
        [Message::Spawn { program, args, cwd, .. }]
            if program == "cmd.exe"
                && args == &["/k", "agy", "-r", "agy-session-1"]
                && cwd == &folder
    ));
}

#[test]
fn a_late_resume_scan_is_ignored_after_the_picker_closes() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.show_resume = true;
    app.resume_request = 3;
    let _ = update(&mut app, Msg::ToggleResume);
    let _ = update(
        &mut app,
        Msg::ResumeList {
            request: 3,
            entries: vec![ResumeEntry {
                folder: r"C:\project".into(),
                session: Resumable {
                    agent: Agent::Claude,
                    id: "late-session".into(),
                    title: "Late answer".into(),
                    modified: SystemTime::UNIX_EPOCH,
                },
            }],
            stamps: std::collections::HashMap::new(),
            missing: Vec::new(),
        },
    );
    assert!(app.resumable.is_none());
}

#[test]
fn resume_refresh_replaces_only_changed_projects_and_reports_missing_folders() {
    let old = |folder: &str, id: &str| ResumeEntry {
        folder: folder.into(),
        session: Resumable {
            agent: Agent::Claude,
            id: id.into(),
            title: format!("Old {id}"),
            modified: SystemTime::UNIX_EPOCH,
        },
    };
    let mut app = App::new(None, String::new(), Settings::default());
    app.show_resume = true;
    app.resume_request = 7;
    app.resumable = Some(vec![
        old(r"C:\work\one", "one-old"),
        old(r"C:\work\two", "two-kept"),
    ]);
    let replacement = ResumeEntry {
        folder: r"c:/WORK/ONE".into(),
        session: Resumable {
            agent: Agent::Codex,
            id: "one-new".into(),
            title: "New one".into(),
            modified: SystemTime::UNIX_EPOCH,
        },
    };
    let mut stamps = std::collections::HashMap::new();
    stamps.insert(r"c:/WORK/ONE".into(), 19);

    let _ = update(
        &mut app,
        Msg::ResumeList {
            request: 7,
            entries: vec![replacement],
            stamps,
            missing: vec![r"C:\work\missing".into()],
        },
    );

    let entries = app.resumable.as_ref().expect("resume list");
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().any(|entry| entry.session.id == "one-new"));
    assert!(entries.iter().any(|entry| entry.session.id == "two-kept"));
    assert!(!entries.iter().any(|entry| entry.session.id == "one-old"));
    assert_eq!(app.resume_missing, vec![r"C:\work\missing"]);
}

#[test]
fn resume_projects_use_a_single_reachable_selector_for_many_folders() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.show_resume = true;
    app.settings.recent_folders = (0..20)
        .map(|index| format!("C:\\projects\\project-{index}"))
        .collect();
    let _ = update(&mut app, Msg::ToggleResumeProjects);
    assert!(app.resume_project_menu);
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }

    let _ = update(
        &mut app,
        Msg::ResumeProject(Some("C:\\projects\\project-19".into())),
    );
    assert!(!app.resume_project_menu);
    assert_eq!(
        app.resume_project.as_deref(),
        Some("C:\\projects\\project-19")
    );
}

#[test]
fn project_agent_and_text_filters_are_window_messages() {
    let mut app = App::new(None, String::new(), Settings::default());
    let _ = update(&mut app, Msg::ResumeProject(Some(r"C:\work\dawsha".into())));
    let _ = update(&mut app, Msg::ResumeAgent(Some(Agent::Agy)));
    let _ = update(&mut app, Msg::ResumeQuery("خطة إصدار".into()));

    assert_eq!(app.resume_project.as_deref(), Some(r"C:\work\dawsha"));
    assert_eq!(app.resume_agent, Some(Agent::Agy));
    assert_eq!(app.resume_query, "خطة إصدار");
}

#[test]
fn a_missing_project_folder_does_not_start_the_session() {
    let mut app = App::new(None, String::new(), Settings::default());
    let request = app.resume_check_request;
    let _ = update(
        &mut app,
        Msg::ResumeChecked {
            request,
            entry: ResumeEntry {
                folder: r"C:\no-such-dawsha-folder".into(),
                session: Resumable {
                    agent: Agent::Codex,
                    id: "session".into(),
                    title: "Session".into(),
                    modified: SystemTime::UNIX_EPOCH,
                },
            },
            result: Err("Project folder is missing: C:\\no-such-dawsha-folder".into()),
        },
    );
    assert!(app.unsent.is_empty());
    assert!(app.status.contains("Project folder is missing"));
}

#[test]
fn resume_project_picker_scopes_missing_folder_notice_and_builds_in_the_window() {
    let missing = vec![
        r"C:\work\gone".to_string(),
        r"C:\work\other-gone".to_string(),
    ];
    assert_eq!(
        dawsha_desktop::app::missing_project_notice(&missing, Some(r"C:\work\gone")),
        Some(format!("Project folder is missing: {}", r"C:\work\gone")),
    );
    assert_eq!(
        dawsha_desktop::app::missing_project_notice(&missing, None),
        Some("2 project folders are missing.".into()),
    );
    assert_eq!(
        dawsha_desktop::app::missing_project_notice(&missing, Some(r"C:\work\present")),
        None
    );

    let mut app = App::new(None, String::new(), Settings::default());
    app.show_resume = true;
    app.resume_missing = missing;
    app.settings.recent_folders = vec![r"C:\work\gone".into(), r"C:\work\present".into()];
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
    let _ = update(&mut app, Msg::ResumeProject(Some(r"C:\work\gone".into())));
    assert_eq!(app.resume_project.as_deref(), Some(r"C:\work\gone"));
}

#[test]
fn shell_history_project_key_groups_subfolders_and_linked_worktrees() {
    let root = std::env::temp_dir().join(format!("dawsha-history-project-{}", std::process::id()));
    let project = root.join("project");
    let subfolder = project.join("packages").join("api");
    let worktree = root.join("project-worktree");
    let git_dir = project.join(".git").join("worktrees").join("branch");
    std::fs::create_dir_all(&subfolder).expect("project subfolder should exist");
    std::fs::create_dir_all(&git_dir).expect("worktree metadata should exist");
    std::fs::create_dir_all(&worktree).expect("worktree should exist");
    std::fs::write(git_dir.join("commondir"), "../..\n")
        .expect("common directory should be written");
    std::fs::write(
        worktree.join(".git"),
        format!("gitdir: {}\n", git_dir.display()),
    )
    .expect("worktree link should be written");
    assert_eq!(
        dawsha_desktop::app::shell_history_project_key(&subfolder),
        dawsha_desktop::app::shell_history_project_key(&worktree),
    );
}

#[test]
fn folder_check_resolves_a_temporary_project_and_rejects_missing_paths() {
    let folder =
        std::env::temp_dir().join(format!("dawsha-native-{}-folder-check", std::process::id()));
    std::fs::create_dir_all(&folder).expect("fixture folder is created");
    let resolved = checked_folder(&folder.to_string_lossy()).expect("folder exists");
    assert!(std::path::Path::new(&resolved).is_dir());
    assert!(!resolved.starts_with(r"\\?\"));
    let missing = folder.join("missing");
    assert!(checked_folder(&missing.to_string_lossy())
        .unwrap_err()
        .contains("Project folder is missing"));
}

#[test]
fn a_late_folder_check_does_not_start_a_session_after_the_picker_closes() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.resume_check_request = 9;
    let _ = update(
        &mut app,
        Msg::ResumeChecked {
            request: 8,
            entry: ResumeEntry {
                folder: r"C:\project".into(),
                session: Resumable {
                    agent: Agent::Claude,
                    id: "late-check".into(),
                    title: "Late check".into(),
                    modified: SystemTime::UNIX_EPOCH,
                },
            },
            result: Ok(r"C:\project".into()),
        },
    );
    assert!(app.unsent.is_empty());
}

#[test]
fn project_shell_history_loads_into_the_window_and_old_project_answers_are_ignored() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.shell_history.open = true;
    app.shell_history.folder = Some(r"C:\work\dawsha".into());
    app.shell_history.request = 2;
    let entry = dawsha_store::shell_history::ShellHistoryEntry {
        command: "cargo test -q".into(),
        cwd: r"C:\work\dawsha".into(),
        at: 42,
    };

    let _ = update(
        &mut app,
        Msg::ShellHistoryLoaded {
            folder: r"C:\work\dawsha".into(),
            request: 2,
            entries: Ok((vec![entry.clone()], false)),
        },
    );
    assert_eq!(app.shell_history.entries, Some(vec![entry]));

    let _ = update(
        &mut app,
        Msg::ShellHistoryLoaded {
            folder: r"C:\work\other".into(),
            request: 1,
            entries: Ok((Vec::new(), false)),
        },
    );
    assert_eq!(app.shell_history.entries.as_ref().map(Vec::len), Some(1));
}

#[test]
fn shell_history_uses_the_focused_pane_folder_before_the_last_opened_folder() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::snapshot::{Cursor, Snapshot};
    use dawsha_supervisor::pane_env::Launch;

    let mut app = App::new(
        None,
        String::new(),
        Settings {
            folder: Some(r"C:\work\project".into()),
            ..Settings::default()
        },
    );
    let snapshot = Snapshot {
        session: SessionId(9),
        generation: 1,
        seq: 0,
        cols: 80,
        rows: 24,
        lines: vec![String::new()],
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    let mut pane = Pane::new(snapshot, Kind::Shell);
    pane.launch = Some(Launch {
        pid: 1,
        started_at: 1,
        cwd: r"C:\work\project\packages\api".into(),
    });
    app.panes.push(pane);

    let _ = update(&mut app, Msg::ToggleShellHistory);

    assert_eq!(
        app.shell_history.folder.as_deref(),
        Some(r"C:\work\project\packages\api")
    );
}

#[test]
fn choosing_a_shell_history_command_types_it_without_running_it() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::snapshot::{Cursor, Snapshot};

    let mut app = App::new(None, String::new(), Settings::default());
    let snapshot = Snapshot {
        session: SessionId(7),
        generation: 1,
        seq: 0,
        cols: 80,
        rows: 24,
        lines: vec![String::new()],
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    app.panes.push(Pane::new(snapshot, Kind::Shell));
    app.shell_history.open = true;

    let _ = update(&mut app, Msg::TypeShellHistory("git status".into()));

    assert!(!app.shell_history.open);
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::Input { bytes, .. }] if bytes == b"git status"
    ));
}

#[test]
fn typing_and_enter_in_a_shell_only_send_input() {
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::Message;
    use dawsha_core::snapshot::{Cursor, Snapshot};

    let mut app = App::new(None, String::new(), Settings::default());
    let snapshot = Snapshot {
        session: SessionId(8),
        generation: 1,
        seq: 0,
        cols: 80,
        rows: 24,
        lines: vec![String::new()],
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    app.panes.push(Pane::new(snapshot, Kind::Shell));

    let _task = update(&mut app, Msg::Paste(Some("sudo ssh user@host\r".into())));
    assert!(app.shell_history.entries.is_none());
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::PasteText { session: SessionId(8), text }] if text == "sudo ssh user@host\r"
    ));
}
