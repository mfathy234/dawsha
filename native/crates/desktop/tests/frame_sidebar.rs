//! The sidebar through the window's own messages: folding, menus, projects, folders and the find key.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::sidebar::{projects, sessions, Menu, SidebarMsg};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::frame::model::State;
use dawsha_desktop::frame::project::Sort;
use dawsha_desktop::settings::Settings;
use dawsha_supervisor::pane_env::Launch;
use iced::keyboard::{self, key, Key, Modifiers};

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
fn folding_to_the_rail_widens_the_panes_and_is_kept() {
    let mut app = app();
    let before = app.grid_area();
    send(&mut app, SidebarMsg::Collapse);
    assert!(app.settings.sidebar.collapsed);
    assert_eq!(app.sidebar_width(), 64.0);
    assert!(app.grid_area().w > before.w + 200.0);
}

#[test]
fn a_menu_opens_once_and_escape_closes_it() {
    let mut app = app();
    send(&mut app, SidebarMsg::Menu(Menu::Sort(100.0)));
    assert!(app.sidebar.menu.is_some());
    send(&mut app, SidebarMsg::Menu(Menu::Sort(100.0)));
    assert!(app.sidebar.menu.is_none());
    send(&mut app, SidebarMsg::Menu(Menu::Sort(100.0)));
    let _ = update(&mut app, Msg::Key(escape()));
    assert!(app.sidebar.menu.is_none());
    send(&mut app, SidebarMsg::Sort(Sort::Name));
    assert_eq!(app.settings.sidebar.sort, Sort::Name);
}

fn press(key: Key, modifiers: Modifiers) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

fn escape() -> keyboard::Event {
    press(Key::Named(key::Named::Escape), Modifiers::empty())
}

#[test]
fn the_filter_key_opens_the_rail_for_the_find_field() {
    let mut app = app();
    // In a terminal the same key opens its outline.
    app.panes.clear();
    send(&mut app, SidebarMsg::Collapse);
    let _ = update(
        &mut app,
        Msg::Key(press(
            Key::Character("o".into()),
            Modifiers::CTRL | Modifiers::SHIFT,
        )),
    );
    assert!(!app.settings.sidebar.collapsed);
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

#[test]
fn an_old_folder_answer_is_ignored() {
    let mut app = app();
    let billing = id_of(&app, "billing-api");
    let old = r"C:\w\billing-api".to_string();
    send(
        &mut app,
        SidebarMsg::Located(billing.clone(), old.clone(), Some(r"C:\n\billing".into())),
    );
    send(
        &mut app,
        SidebarMsg::Located(billing.clone(), old, Some(r"C:\n\late".into())),
    );
    let folder = projects(&app)
        .into_iter()
        .find(|p| p.id == billing)
        .map(|p| p.folder);
    assert_eq!(folder.as_deref(), Some(r"C:\n\billing"));
}

#[test]
fn a_real_folder_check_marks_only_the_missing_one() {
    let dir = std::env::temp_dir().join(format!("dawsha-frame-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp folder");
    let there = dir.display().to_string();
    let gone = dir.join("gone").display().to_string();
    let found: Vec<(String, bool)> = [&there, &gone]
        .iter()
        .map(|f| ((*f).clone(), std::path::Path::new(f.as_str()).is_dir()))
        .collect();
    let mut app = app();
    send(&mut app, SidebarMsg::Checked(found));
    assert!(app.sidebar.missing.contains(&gone));
    assert!(!app.sidebar.missing.contains(&there));
    let _ = std::fs::remove_dir_all(&dir);
}
