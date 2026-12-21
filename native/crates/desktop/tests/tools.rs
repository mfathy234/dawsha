//! Tools workspace navigation and isolated screen behavior.

use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::settings::Settings;

#[test]
fn tools_workspace_opens_without_creating_terminal_sessions() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;

    let _ = update(&mut app, Msg::SetLayout(Layout::Tools));

    assert_eq!(app.layout, Layout::Tools);
    assert!(app.panes.is_empty());
}
