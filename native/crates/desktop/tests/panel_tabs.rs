use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::{PanelTab, SESSION_REFRESH};
use dawsha_desktop::services::Locations;
use dawsha_desktop::settings::Settings;
use std::time::Instant;

fn window() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.window = iced::Size::new(1280.0, 800.0);
    app.locations = Locations::default();
    app
}

#[test]
fn the_panel_has_four_tabs_and_the_new_ones_start_closed() {
    let app = window();
    assert_eq!(app.panel.tab, PanelTab::Accounts);
    assert!(!app.panel.skills.busy);
    assert!(!app.panel.session.loading);
}

#[test]
fn the_session_tab_is_due_only_while_open_and_after_the_refresh_interval() {
    let mut app = window();
    let now = Instant::now();
    assert!(!app.panel.session_due(now), "a closed panel reads nothing");
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    let _ = update(&mut app, Msg::SessionLoaded(Ok(Vec::new())));
    assert!(
        !app.panel.session_due(Instant::now()),
        "a fresh read is kept"
    );
    let later = Instant::now() + SESSION_REFRESH;
    assert!(
        app.panel.session_due(later),
        "after the interval it reads again"
    );
}

#[test]
fn a_session_read_that_is_running_is_not_started_twice() {
    let mut app = window();
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    assert!(app.panel.session.loading);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    assert!(app.panel.session.loading);
    assert!(app.panel.session.outputs.is_empty());
}

#[test]
fn a_finished_session_read_marks_the_tab_loaded_even_when_empty() {
    let mut app = window();
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    let _ = update(&mut app, Msg::SessionLoaded(Ok(Vec::new())));
    assert!(app.panel.session.loaded);
    assert!(!app.panel.session.loading);
    assert!(app.panel.session.error.is_none());
}
