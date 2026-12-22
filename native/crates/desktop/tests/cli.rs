//! Local CLI requests follow the same native messages as window actions.

use dawsha_cli::{Reply, Request};
use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::cli::handle;
use dawsha_desktop::settings::Settings;
use std::sync::mpsc;

fn request(args: &[&str]) -> Request {
    request_at(args, &temp_root().to_string_lossy())
}

fn request_at(args: &[&str], cwd: &str) -> Request {
    Request {
        args: args.iter().map(|arg| (*arg).to_string()).collect(),
        cwd: cwd.to_string(),
        tty: Some(true),
        pane: None,
    }
}

fn run(app: &mut App, args: &[&str]) -> Reply {
    let (sender, receiver) = mpsc::channel();
    let _task = handle(app, request(args), sender);
    receiver.try_recv().unwrap_or_else(|_| Reply {
        ok: false,
        exit: 1,
        out: "No reply.".into(),
    })
}

#[test]
fn cli_layout_and_missions_commands_use_layout_messages() {
    let mut app = App::new(None, String::new(), Settings::default());

    let reply = run(&mut app, &["open", "files"]);
    assert!(reply.ok);
    assert_eq!(app.layout, Layout::Files);

    let reply = run(&mut app, &["missions"]);
    assert!(reply.ok);
    assert_eq!(app.layout, Layout::Missions);
}

#[test]
fn mission_tool_requests_are_answered_off_the_window_thread() {
    let mut app = App::new(None, String::new(), Settings::default());
    let (sender, receiver) = mpsc::channel();
    let _task = handle(&mut app, request(&["missions", "list"]), sender);

    assert_eq!(
        receiver.try_recv(),
        Err(mpsc::TryRecvError::Empty),
        "the bridge answers from its background task"
    );
    assert_eq!(app.layout, Layout::Grid);
}

#[test]
fn cli_rejects_a_missing_start_folder_without_changing_the_window() {
    let mut app = App::new(None, String::new(), Settings::default());
    let reply = run(&mut app, &["start", r"C:\folder-that-does-not-exist"]);

    assert!(!reply.ok);
    assert_eq!(app.layout, Layout::Grid);
    assert!(app.settings.folder.is_none());
}

#[test]
fn cli_lists_projects_from_the_window_settings_and_says_saved_layouts_are_not_available() {
    let first = temp_root().join(format!("dawsha-cli-list-a-{}", std::process::id()));
    let second = temp_root().join(format!("dawsha-cli-list-b-{}", std::process::id()));
    std::fs::create_dir_all(&first).expect("first folder");
    std::fs::create_dir_all(&second).expect("second folder");
    let settings = Settings {
        recent_folders: vec![
            first.to_string_lossy().into_owned(),
            second.to_string_lossy().into_owned(),
        ],
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);

    let listed = run(&mut app, &["ls"]);
    assert!(listed.ok);
    assert!(listed.out.starts_with("NAME"));
    assert!(listed.out.contains("AGENT"));
    assert!(listed.out.contains(&first.to_string_lossy().to_string()));
    assert!(listed.out.contains(&second.to_string_lossy().to_string()));
    assert_eq!(
        run(&mut app, &["layouts"]).out,
        "Saved layouts are not available in this version."
    );
    let _ = std::fs::remove_dir_all(first);
    let _ = std::fs::remove_dir_all(second);
}

#[test]
fn cli_add_canonicalizes_and_adds_a_folder_through_the_window_message() {
    let folder = temp_root().join(format!("dawsha-cli-add-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temp folder");
    let cwd = temp_root().to_string_lossy().into_owned();
    let path = folder
        .strip_prefix(temp_root())
        .expect("under temp folder")
        .to_string_lossy()
        .into_owned();
    let mut app = App::new(None, String::new(), Settings::default());
    let (sender, receiver) = mpsc::channel();
    let _task = handle(&mut app, request_at(&["add", &path], &cwd), sender);
    let reply = receiver.recv().expect("window replies");

    assert!(reply.ok);
    let folder_text = folder.to_string_lossy().into_owned();
    assert!(
        app.settings
            .recent_folders
            .iter()
            .any(|item| dawsha_desktop::recent::same(item, &folder_text)),
        "reply={reply:?}, folder={folder_text:?}, recent={:?}, status={:?}",
        app.settings.recent_folders,
        app.status
    );
    assert!(app.settings.folder.is_none());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn cli_add_rejects_duplicate_names_and_saves_custom_names_without_changing_the_active_folder() {
    let folder =
        temp_root().join(format!("dawsha-cli-add-existing-{}", std::process::id()));
    let named_folder =
        temp_root().join(format!("dawsha-cli-add-named-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temp folder");
    std::fs::create_dir_all(&named_folder).expect("named temp folder");
    let folder_text = folder.to_string_lossy().into_owned();
    let named_text = named_folder.to_string_lossy().into_owned();
    let settings = Settings {
        recent_folders: vec![folder_text.clone()],
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);

    let duplicate = run(&mut app, &["add", &folder_text]);
    assert!(!duplicate.ok);
    assert!(duplicate.out.contains("already exists"));
    let named = run(&mut app, &["add", &named_text, "--name", "Arabic مشروع"]);
    assert!(named.ok);
    assert_eq!(
        app.settings
            .project_names
            .get(&named_text)
            .map(String::as_str),
        Some("Arabic مشروع")
    );
    assert!(run(&mut app, &["ls"]).out.contains("Arabic مشروع"));
    assert!(app.settings.folder.is_none());
    let _ = std::fs::remove_dir_all(folder);
    let _ = std::fs::remove_dir_all(named_folder);
}

#[test]
fn cli_sessions_and_resume_picker_are_reachable_from_window_messages() {
    let mut app = App::new(None, String::new(), Settings::default());
    let (sender, receiver) = mpsc::channel();
    let _task = update(&mut app, Msg::CliSessions(sender, None, Vec::new()));
    assert_eq!(
        receiver.recv().expect("window replies").out,
        "No earlier sessions found."
    );
    let (sender, receiver) = mpsc::channel();
    let _task = handle(&mut app, request(&["resume"]), sender);
    let reply = receiver.recv().expect("window replies");
    assert!(reply.ok);
    assert_eq!(reply.out, "Opened the resume picker");
    assert!(app.show_resume);
}

#[test]
fn cli_sessions_reports_unknown_project_from_window_settings() {
    let mut app = App::new(None, String::new(), Settings::default());
    let reply = run(&mut app, &["sessions", "missing"]);

    assert!(!reply.ok);
    assert_eq!(reply.out, "No project named 'missing'. Run dawsha ls.");
}

#[test]
fn cli_tick_drains_requests_received_from_the_socket_thread() {
    let mut app = App::new(None, String::new(), Settings::default());
    let (inbox, receiver) = mpsc::channel();
    let (reply, answer) = mpsc::channel();
    app.cli_receiver = Some(receiver);
    inbox
        .send((request(&["missions"]), reply))
        .expect("send test request");

    let _task = dawsha_desktop::app::update(&mut app, Msg::Tick);

    assert_eq!(answer.recv().map(|value| value.ok), Ok(true));
    assert_eq!(app.layout, Layout::Missions);
}

#[test]
fn cli_sessions_and_resume_last_do_not_read_transcripts_on_the_window_thread() {
    let mut app = App::new(None, String::new(), Settings::default());
    for args in [&["sessions"][..], &["resume", "--last"][..]] {
        let (sender, receiver) = mpsc::channel();
        let _task = handle(&mut app, request(args), sender);
        assert_eq!(
            receiver.try_recv(),
            Err(mpsc::TryRecvError::Empty),
            "{args:?} answered before its background read"
        );
    }
}

#[test]
fn cli_says_saved_layouts_and_agent_updates_are_not_available() {
    let mut app = App::new(None, String::new(), Settings::default());
    for args in [&["layouts"][..], &["open", "Morning"][..]] {
        let reply = run(&mut app, args);
        assert!(!reply.ok);
        assert_eq!(
            reply.out,
            "Saved layouts are not available in this version."
        );
    }
    let reply = run(&mut app, &["update-agents"]);
    assert!(!reply.ok);
    assert_eq!(
        reply.out,
        "Updating agents is not available in this version."
    );
}

#[test]
fn start_with_a_project_name_opens_that_project_or_says_there_is_none() {
    let folder = temp_root().join(format!("dawsha-cli-named-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    let settings = Settings {
        recent_folders: vec![folder.to_string_lossy().into_owned()],
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    let name = folder
        .file_name()
        .expect("name")
        .to_string_lossy()
        .into_owned();

    let reply = run(&mut app, &["start", &name]);
    assert!(reply.ok, "{}", reply.out);
    assert_eq!(
        app.settings.folder,
        app.settings.recent_folders.first().cloned()
    );

    let reply = run(&mut app, &["start", "no-such-project"]);
    assert!(!reply.ok);
    assert!(reply.out.contains("no-such-project"), "{}", reply.out);
}

#[test]
fn network_and_device_paths_are_refused_unless_a_project_holds_them() {
    let folder = temp_root().join(format!("dawsha-cli-device-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    let device = format!(r"\\?\{}", folder.display());
    let mut app = App::new(None, String::new(), Settings::default());

    for words in [["add", device.as_str()], ["start", device.as_str()]] {
        let reply = run(&mut app, &words);
        assert!(!reply.ok, "{words:?}: {}", reply.out);
    }
    assert!(app.settings.recent_folders.is_empty());
}

/// The temp folder by its full name: some PCs hand it out shortened (RUNNER~1), the app saves it in full.
fn temp_root() -> std::path::PathBuf {
    let temp = std::env::temp_dir();
    let full = std::fs::canonicalize(&temp).unwrap_or(temp);
    let text = full.to_string_lossy().into_owned();
    std::path::PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}
