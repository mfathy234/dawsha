//! No unasked message at start, one menu per target, and a session that keeps its folder.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::sidebar::{projects, sessions, Menu, SidebarMsg};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;

fn send(app: &mut App, message: SidebarMsg) {
    let _ = update(app, Msg::Sidebar(message));
}

#[test]
fn a_folder_outside_git_shows_no_message() {
    let dir = std::env::temp_dir().join(format!("dawsha-nogit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp folder");
    let mut app = App::new(None, String::new(), Settings::default());
    let _ = update(&mut app, Msg::UseFolder(dir.display().to_string()));
    assert_eq!(app.status, "", "nobody asked about git");
    assert!(app.setup_note.contains("not a git repository"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_notification_that_failed_in_the_background_shows_no_message() {
    let mut app = App::new(None, String::new(), Settings::default());
    let _ = update(&mut app, Msg::Notified(Err("no toast here".into())));
    assert_eq!(app.status, "");
    assert_eq!(app.notes.problem.as_deref(), Some("no toast here"));
}

#[test]
fn another_projects_menu_replaces_the_open_one() {
    let mut app = App::new(None, String::new(), Settings::default());
    send(&mut app, SidebarMsg::Menu(Menu::Project("a".into(), 100.0)));
    send(&mut app, SidebarMsg::Menu(Menu::Project("b".into(), 140.0)));
    assert_eq!(app.sidebar.menu, Some(Menu::Project("b".into(), 140.0)));
    send(&mut app, SidebarMsg::Menu(Menu::Project("b".into(), 90.0)));
    assert_eq!(app.sidebar.menu, None, "the same target closes it");
}

#[test]
fn a_session_without_launch_data_keeps_the_folder_it_started_in() {
    let mut settings = Settings {
        folder: Some(r"C:\w\first".into()),
        ..Settings::default()
    };
    settings.sidebar.add_folder(r"C:\w\first");
    settings.sidebar.add_folder(r"C:\w\second");
    let mut app = App::new(None, String::new(), settings);
    let id = SessionId(1);
    dawsha_desktop::app::apply(
        &mut app,
        Message::Info {
            session: id,
            command: "claude.exe".into(),
        },
    );
    dawsha_desktop::app::apply(
        &mut app,
        Message::Snapshot(Snapshot {
            session: id,
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 1,
            lines: vec![String::new()],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    let first = sessions(&app)[0].project.clone();
    app.settings.folder = Some(r"C:\w\second".into());
    assert_eq!(sessions(&app)[0].project, first);
    assert!(projects(&app).iter().any(|p| p.id == first));
}
