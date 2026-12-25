//! The Sessions layouts never end a session by themselves, and only a web address is ever opened.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, LinkRun, Snapshot};
use dawsha_desktop::app::sessions::SessionsMsg;
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::web_links::{self, Once, REPEAT};
use std::sync::Mutex;
use std::time::Instant;

static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(url: &str) -> Result<(), String> {
    OPENED.lock().expect("record").push(url.to_string());
    Ok(())
}

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    for id in 1..=3 {
        let session = SessionId(id);
        apply(
            &mut app,
            Message::Info {
                session,
                command: "claude.exe".into(),
            },
        );
        apply(
            &mut app,
            Message::Snapshot(Snapshot {
                session,
                generation: 1,
                seq: 0,
                cols: 60,
                rows: 1,
                lines: vec!["run this".into()],
                styles: Vec::new(),
                cursor: Cursor { row: 0, col: 0 },
            }),
        );
    }
    app
}

fn killed(app: &App) -> bool {
    app.unsent.iter().any(|m| matches!(m, Message::Kill { .. }))
}

#[test]
fn changing_layouts_keeps_every_session() {
    let mut app = app();
    for layout in [Layout::Board, Layout::Panel, Layout::Focus, Layout::Grid] {
        let _ = update(&mut app, Msg::SetLayout(layout));
        assert_eq!(app.panes.len(), 3, "{layout:?}");
    }
    let _ = update(&mut app, Msg::Sessions(SessionsMsg::AskClose(vec![1, 2])));
    let _ = update(&mut app, Msg::Sessions(SessionsMsg::KeepOpen));
    let _ = update(&mut app, Msg::Sessions(SessionsMsg::ConfirmClose));
    assert!(!killed(&app));
    assert_eq!(app.panes.len(), 3);
}

#[test]
fn only_web_addresses_are_found_or_opened() {
    let found = web_links::plain("(https://a.example/x). javascript:alert(1) file://c/x");
    let urls: Vec<&str> = found.iter().map(|f| f.url.as_str()).collect();
    assert_eq!(urls, ["https://a.example/x"]);

    let mut app = app();
    app.panes[0].links = vec![LinkRun {
        row: 0,
        col: 0,
        len: 3,
        url: "file:///c:/windows/system32/calc.exe".into(),
    }];
    assert_eq!(web_links::at(&app.panes[0], 0, 1), None);

    app.sessions.opener = Some(record);
    for url in [
        "file:///c:/x",
        "https://a.example/\u{1}",
        "https://a.example/",
        "https://a.example/",
    ] {
        let _ = update(&mut app, Msg::Sessions(SessionsMsg::OpenLink(url.into())));
    }
    assert_eq!(*OPENED.lock().expect("record"), ["https://a.example/"]);
}

#[test]
fn one_click_opens_once() {
    let mut once = Once::default();
    let start = Instant::now();
    assert!(once.allow(start));
    assert!(!once.allow(start));
    assert!(once.allow(start + REPEAT));
}

#[test]
fn a_new_session_keeps_the_view_the_person_chose() {
    use dawsha_desktop::app::sidebar::SidebarMsg;
    use dawsha_desktop::frame::project::Project;
    let folder = std::env::temp_dir().join(format!("dawsha-view-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("project folder");
    for (chosen, shown) in [
        (Layout::Panel, Layout::Panel),
        (Layout::Grid, Layout::Grid),
        // The board cannot show a session, but it stays the choice.
        (Layout::Board, Layout::Grid),
    ] {
        for from in [chosen, Layout::Home] {
            let mut app = app();
            let project = Project::new(&folder.to_string_lossy());
            let id = project.id.clone();
            app.settings.sidebar.projects.push(project);
            let _ = update(&mut app, Msg::SetLayout(chosen));
            let _ = update(&mut app, Msg::SetLayout(from));

            let _ = update(&mut app, Msg::Sidebar(SidebarMsg::Start(id, 0)));

            assert_eq!(app.layout, shown, "{chosen:?} from {from:?}");
            assert_eq!(app.settings.sessions.layout, chosen, "from {from:?}");
        }
    }
    std::fs::remove_dir_all(&folder).expect("clean up");
}
