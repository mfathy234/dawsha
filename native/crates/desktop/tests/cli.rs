//! Local CLI requests follow the same native messages as window actions.

use dawsha_cli::{Reply, Request};
use dawsha_desktop::app::{App, Layout, Msg};
use dawsha_desktop::cli::handle;
use dawsha_desktop::settings::Settings;
use std::sync::mpsc;

fn request(args: &[&str]) -> Request {
    Request {
        args: args.iter().map(|arg| (*arg).to_string()).collect(),
        cwd: std::env::temp_dir().display().to_string(),
        tty: Some(true),
        pane: None,
    }
}

fn run(app: &mut App, args: &[&str]) -> Reply {
    let (sender, receiver) = mpsc::channel();
    let _task = handle(app, request(args), sender);
    receiver.recv().unwrap_or_else(|_| Reply {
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
fn cli_rejects_a_missing_start_folder_without_changing_the_window() {
    let mut app = App::new(None, String::new(), Settings::default());
    let reply = run(&mut app, &["start", r"C:\folder-that-does-not-exist"]);

    assert!(!reply.ok);
    assert_eq!(app.layout, Layout::Grid);
    assert!(app.settings.folder.is_none());
}

#[test]
fn cli_keeps_commands_without_native_state_in_preview() {
    let mut app = App::new(None, String::new(), Settings::default());
    let reply = run(&mut app, &["layouts"]);

    assert_eq!(reply, Reply::preview("layouts"));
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
