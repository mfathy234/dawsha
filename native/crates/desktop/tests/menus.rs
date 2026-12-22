//! Window access and filtering for Resume, recordings and project shell history menus.

use dawsha_core::message::Message;
use dawsha_core::recording::RecordingEntry;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::panel::PanelTab;
use dawsha_desktop::settings::Settings;
use dawsha_store::shell_history::ShellHistoryEntry;

fn recording(id: &str, title: &str, project: &str, agent: &str) -> RecordingEntry {
    RecordingEntry {
        id: id.into(),
        title: title.into(),
        project_name: project.into(),
        agent: agent.into(),
        cwd: format!("C:\\projects\\{project}"),
        started_at: 1_800_000_000_000,
        ended_at: Some(1_800_000_005_000),
        bytes: 4096,
        live: false,
    }
}

#[test]
fn recordings_picker_searches_and_the_history_menu_is_reachable() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.panel.open = true;
    app.panel.tab = PanelTab::Recordings;
    apply(
        &mut app,
        Message::Recordings {
            entries: vec![
                recording("2026-12-22/claude", "Arabic session", "alpha", "claude"),
                recording("2026-12-22/codex", "Build cleanup", "beta", "codex"),
            ],
        },
    );
    let _ = update(&mut app, Msg::RecordingSearch("codex".into()));
    assert_eq!(app.panel.recordings.filtered_entries.len(), 1);
    assert_eq!(
        app.panel.recordings.filtered_entries[0].id,
        "2026-12-22/codex"
    );
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }

    app.panel.open = false;
    app.shell_history.open = true;
    app.shell_history.entries = Some(vec![ShellHistoryEntry {
        command: "cargo test".into(),
        cwd: "C:\\projects\\beta".into(),
        at: 1,
    }]);
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
}
