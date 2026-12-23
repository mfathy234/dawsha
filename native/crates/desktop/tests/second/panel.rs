use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::Confirm;
use dawsha_desktop::services::AccountOp;
use dawsha_desktop::settings::Settings;

fn window() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.window = iced::Size::new(1280.0, 800.0);
    app
}

fn remove_work() -> Confirm {
    Confirm {
        op: AccountOp::Remove("work-id".into()),
        label: "Work".into(),
    }
}

#[test]
fn asking_to_remove_an_account_changes_nothing_until_confirmed() {
    let mut app = window();
    let _ = update(&mut app, Msg::AskAccount(remove_work()));
    assert_eq!(app.panel.accounts.confirm, Some(remove_work()));
    assert!(!app.panel.accounts.busy);
    assert!(app.panel.accounts.view.is_none());
}

#[test]
fn autostart_waits_and_is_skipped_when_sessions_came_back() {
    use dawsha_desktop::app::{autostart_indexes, run_autostart, App, AUTOSTART_WAIT};
    assert_eq!(autostart_indexes("shell, Claude,nope,agy"), [0, 1, 3]);
    let mut app = App::new(None, String::new(), Default::default());
    app.pending_autostart = vec![0];
    run_autostart(&mut app);
    assert_eq!(app.pending_autostart, [0], "nothing runs before the wait");
    app.started = std::time::Instant::now() - AUTOSTART_WAIT;
    app.panes.push(dawsha_desktop::pane::Pane::new(
        dawsha_core::snapshot::Snapshot {
            session: dawsha_core::ids::SessionId(9),
            generation: 1,
            seq: 0,
            cols: 10,
            rows: 1,
            lines: vec![String::new()],
            styles: vec![],
            cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
        },
        dawsha_desktop::pane::Kind::Shell,
    ));
    run_autostart(&mut app);
    assert!(app.pending_autostart.is_empty());
    assert_eq!(app.panes.len(), 1, "a restored session means no new panes");
}
