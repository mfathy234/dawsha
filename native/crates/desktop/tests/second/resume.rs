//! Window messages for Resume, project checks and project shell history.

use dawsha_agents::scan::{Agent, Resumable};
use dawsha_core::message::Message;
use dawsha_desktop::app::ResumeEntry;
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
