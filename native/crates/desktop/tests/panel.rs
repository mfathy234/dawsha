use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::{Confirm, PanelTab};
use dawsha_desktop::services::AccountOp;
use dawsha_desktop::settings::Settings;
use dawsha_desktop::theme::PANEL_WIDTH;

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
fn the_panel_starts_closed_on_the_accounts_tab() {
    let app = window();
    assert!(!app.panel.open);
    assert_eq!(app.panel.tab, PanelTab::Accounts);
}

#[test]
fn toggling_the_panel_opens_and_closes_it_and_narrows_the_grid() {
    let mut app = window();
    let before = app.grid_area().w;
    let _ = update(&mut app, Msg::TogglePanel);
    assert!(app.panel.open);
    assert!((before - app.grid_area().w - PANEL_WIDTH).abs() < 0.5);
    let _ = update(&mut app, Msg::TogglePanel);
    assert!(!app.panel.open);
    assert!((before - app.grid_area().w).abs() < 0.5);
}

#[test]
fn selecting_a_tab_shows_that_tab() {
    let mut app = window();
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Usage));
    assert_eq!(app.panel.tab, PanelTab::Usage);
    assert!(
        app.panel.usage.loading,
        "opening the Usage tab starts a read"
    );
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Accounts));
    assert_eq!(app.panel.tab, PanelTab::Accounts);
    assert!(app.panel.open);
}

#[test]
fn a_tab_selected_while_closed_is_remembered_without_reading() {
    let mut app = window();
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Usage));
    assert_eq!(app.panel.tab, PanelTab::Usage);
    assert!(!app.panel.usage.loading);
}

#[test]
fn cancelling_the_removal_clears_the_dialog_and_does_nothing_else() {
    let mut app = window();
    let _ = update(&mut app, Msg::AskAccount(remove_work()));
    let _ = update(&mut app, Msg::CancelAccount);
    assert!(app.panel.accounts.confirm.is_none());
    assert!(!app.panel.accounts.busy);
}

#[test]
fn confirming_without_a_question_changes_nothing() {
    let mut app = window();
    let _ = update(&mut app, Msg::ConfirmAccount);
    assert!(app.panel.accounts.confirm.is_none());
    assert!(!app.panel.accounts.busy);
}

#[test]
fn a_confirmed_change_waits_while_a_read_is_running() {
    let mut app = window();
    let _ = update(&mut app, Msg::SaveAccount);
    assert!(app.panel.accounts.busy);
    let _ = update(&mut app, Msg::AskAccount(remove_work()));
    let _ = update(&mut app, Msg::ConfirmAccount);
    assert_eq!(app.panel.accounts.confirm, Some(remove_work()));
    assert!(app.panel.accounts.busy);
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
