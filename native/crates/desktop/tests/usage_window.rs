//! Usage range and CSV export controls update isolated window state.

use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::PanelTab;
use dawsha_desktop::services::{export_usage, load_usage, UsageLocations};
use dawsha_desktop::settings::Settings;
use dawsha_usage::csv::{ExportGrouping, ExportRange};
use dawsha_usage::scan::Homes;
use dawsha_usage::service::ExportRequest;
use std::fs;
use std::path::PathBuf;

fn scratch() -> PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-usage-window-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create isolated usage folder");
    root
}

#[test]
fn usage_window_shows_thirty_days_and_keeps_export_choices_and_reveal_target() {
    let root = scratch();
    let locations = UsageLocations {
        homes: Homes {
            claude: root.join("claude"),
            codex: root.join("codex"),
            agy: root.join("agy"),
        },
        history: root.join("usage-history.json"),
    };
    let report = load_usage(Some(&locations), 1_700_000_000_000, &[]).expect("read temp usage");
    assert!(report.month.empty.is_some());

    let mut app = App::new(None, String::new(), Settings::default());
    app.panel.open = true;
    app.panel.tab = PanelTab::Usage;
    let _ = update(&mut app, Msg::UsageLoaded(Ok(report)));
    let _ = update(&mut app, Msg::UsageExportRange(ExportRange::All));
    let _ = update(&mut app, Msg::UsageExportGrouping(ExportGrouping::Session));
    assert_eq!(app.panel.usage.export_range, ExportRange::All);
    assert_eq!(app.panel.usage.export_grouping, ExportGrouping::Session);

    let path = export_usage(
        Some(&locations),
        &root,
        ExportRequest {
            range: app.panel.usage.export_range,
            grouping: app.panel.usage.export_grouping,
        },
        1_700_000_000_000,
        &[],
    )
    .expect("export isolated CSV");
    let root = dawsha_desktop::path_utils::plain_path(
        &fs::canonicalize(&root).expect("canonical temp folder"),
    );
    assert!(path.starts_with(&root));
    assert!(fs::read_to_string(&path)
        .expect("read CSV")
        .starts_with('\u{feff}'));
    let _ = update(&mut app, Msg::UsageExported(Ok(Some(path.clone()))));
    assert_eq!(app.panel.usage.export_file.as_deref(), Some(path.as_path()));
    let _window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_window);
    let _ = update(&mut app, Msg::RevealUsageExport);
    assert_eq!(app.panel.usage.export_file.as_deref(), Some(path.as_path()));
    let _ = fs::remove_dir_all(root);
}
