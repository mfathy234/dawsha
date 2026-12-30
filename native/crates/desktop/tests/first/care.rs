//! A name the owner gave a session outlives the window that gave it.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::care::CareMsg;
use dawsha_desktop::app::sessions::SessionsMsg;
use dawsha_desktop::app::sidebar::SidebarMsg;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::settings::{self, Settings};

fn window(settings: Settings) -> App {
    let mut app = App::new(None, String::new(), settings);
    let session = SessionId(1);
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
            cols: 20,
            rows: 1,
            lines: vec![String::new()],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    apply(
        &mut app,
        Message::Started {
            session,
            pid: 1,
            started_at: 7,
            cwd: "C:\\work\\dawsha".into(),
        },
    );
    app
}

fn act(app: &mut App, msg: CareMsg) {
    drop(update(app, Msg::Sidebar(SidebarMsg::Care(msg))));
}

#[test]
fn a_rename_survives_a_restart_of_the_window() {
    let mut first = window(Settings::default());
    act(&mut first, CareMsg::Rename(1));
    act(
        &mut first,
        CareMsg::RenameText("  فواتير   refactor ".into()),
    );
    act(&mut first, CareMsg::RenameSave);
    assert_eq!(first.panes[0].name, "فواتير refactor");
    let checks = dawsha_desktop::sessions_prefs::SideTab::Checks;
    drop(update(&mut first, Msg::Sessions(SessionsMsg::Tab(checks))));

    let (saved, warnings) = settings::parse(&settings::to_json(&first.settings));
    assert!(warnings.is_empty(), "{warnings:?}");
    let second = window(saved);
    assert_eq!(second.panes[0].name, "فواتير refactor");
    assert_eq!(second.side_tab(), checks);
}
