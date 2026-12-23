//! Local CLI requests follow the same native messages as window actions.

use dawsha_cli::{Reply, Request};
use dawsha_desktop::app::{App, Layout, Msg};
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
fn cli_add_rejects_duplicate_names_and_saves_custom_names_without_changing_the_active_folder() {
    let folder = temp_root().join(format!("dawsha-cli-add-existing-{}", std::process::id()));
    let named_folder = temp_root().join(format!("dawsha-cli-add-named-{}", std::process::id()));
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
