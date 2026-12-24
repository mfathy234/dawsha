//! No unasked message at start, one menu per target, and a session that keeps its folder.
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::sidebar::{projects, sessions};
use dawsha_desktop::app::App;
use dawsha_desktop::settings::Settings;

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
