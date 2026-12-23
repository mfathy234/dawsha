//! The account card's menu, rename and drag: how each one ends.

use dawsha_desktop::accounts_view::{AccountRow, AccountsView};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::PanelTab;
use dawsha_desktop::settings::Settings;

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.panel.open = true;
    app.panel.tab = PanelTab::Accounts;
    let row = |id: &str| AccountRow {
        id: id.into(),
        name: id.into(),
        label: id.into(),
        email: format!("{id}@example.test"),
        plan: None,
        organization: None,
        age: None,
        color: "blue".into(),
        active: false,
        enabled: true,
        needs_login: false,
        limits: Vec::new(),
    };
    app.panel.accounts.view = Some(AccountsView {
        available: true,
        rows: vec![row("one"), row("two")],
        ..AccountsView::default()
    });
    app
}

#[test]
fn enter_saves_the_name_and_a_busy_tab_keeps_what_was_typed() {
    let mut app = app();
    let _ = update(&mut app, Msg::EditAccountLabel(Some("one".into())));
    let _ = update(&mut app, Msg::AccountLabelDraft("عمل".into()));
    app.panel.accounts.busy = true;
    let _ = update(&mut app, Msg::SaveAccountLabel);
    assert_eq!(app.panel.accounts.editing_label, "عمل");
    assert!(app.panel.accounts.editing_id.is_some());
    app.panel.accounts.busy = false;
    let _ = update(&mut app, Msg::SaveAccountLabel);
    assert!(app.panel.accounts.editing_id.is_none());
    assert!(app.accounts.busy());
}
