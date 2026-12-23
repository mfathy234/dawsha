//! The sidebar through the window's own messages: folding, menus, projects, folders and the find key.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::sidebar::{projects, sessions, SidebarMsg};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::frame::model::State;
use dawsha_desktop::settings::Settings;
use dawsha_supervisor::pane_env::Launch;

fn open(app: &mut App, session: u64, folder: &str) {
    let id = SessionId(session);
    dawsha_desktop::app::apply(
        app,
        Message::Info {
            session: id,
            command: "claude.exe".into(),
        },
    );
    dawsha_desktop::app::apply(
        app,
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
    let pane = app.panes.last_mut().expect("a pane");
    pane.launch = Some(Launch {
        pid: 1,
        started_at: session * 1_000_000,
        cwd: folder.into(),
    });
}

fn app() -> App {
    let mut settings = Settings::default();
    for folder in [r"C:\w\acme-web", r"C:\w\billing-api", r"C:\w\مشروع"] {
        settings.sidebar.add_folder(folder);
    }
    let mut app = App::new(None, String::new(), settings);
    open(&mut app, 1, r"C:\w\acme-web");
    open(&mut app, 2, r"C:\w\acme-web\src");
    open(&mut app, 3, r"C:\w\elsewhere");
    app
}

fn send(app: &mut App, message: SidebarMsg) {
    let _ = update(app, Msg::Sidebar(message));
}

fn id_of(app: &App, name: &str) -> String {
    projects(app)
        .into_iter()
        .find(|p| p.name == name)
        .expect("the project")
        .id
}

#[test]
fn a_session_belongs_to_the_project_holding_its_folder() {
    let app = app();
    let listed = sessions(&app);
    let acme = id_of(&app, "acme-web");
    assert_eq!(listed[0].project, acme);
    assert_eq!(listed[1].project, acme, "a sub folder");
    assert_eq!(listed[2].project, id_of(&app, "elsewhere"));
    assert!(listed.iter().all(|s| s.state == State::Idle));
}

#[test]
fn rename_keeps_an_empty_name_out_and_remove_asks_first() {
    let mut app = app();
    let acme = id_of(&app, "acme-web");
    send(&mut app, SidebarMsg::Rename(acme.clone()));
    send(&mut app, SidebarMsg::RenameText("  ".into()));
    send(&mut app, SidebarMsg::SaveRename);
    assert!(app.sidebar.rename.is_some());
    send(&mut app, SidebarMsg::RenameText("Web".into()));
    send(&mut app, SidebarMsg::SaveRename);
    assert_eq!(id_of(&app, "Web"), acme);
    send(&mut app, SidebarMsg::Remove(acme.clone()));
    assert_eq!(app.panes.len(), 3, "nothing happens before the answer");
    send(&mut app, SidebarMsg::Cancel);
    send(&mut app, SidebarMsg::ConfirmRemove);
    assert_eq!(app.panes.len(), 3);
    send(&mut app, SidebarMsg::Remove(acme.clone()));
    send(&mut app, SidebarMsg::ConfirmRemove);
    assert_eq!(app.panes.len(), 1, "its sessions stop with it");
    assert!(projects(&app).iter().all(|p| p.id != acme));
}
