//! Usage range and CSV export controls update isolated window state.

use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use std::fs;

#[test]
fn an_export_over_a_file_of_the_same_name_asks_first() {
    let root = std::env::temp_dir().join(format!("dawsha-usage-replace-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create isolated export folder");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after 1970")
        .as_millis() as i64;
    let mut app = App::new(None, String::new(), Settings::default());
    let kept = root.join(dawsha_usage::csv::export_file_name(
        app.panel.usage.export_range,
        now,
    ));
    fs::write(&kept, "kept").expect("write the earlier export");
    let _ = update(&mut app, Msg::UsageExportPicked(Some(root.clone())));
    assert!(app.panel.usage.replace.is_some());
    let _ = update(&mut app, Msg::UsageExportReplace(false));
    assert!(app.panel.usage.replace.is_none());
    assert_eq!(fs::read_to_string(&kept).expect("still there"), "kept");
    let _ = fs::remove_dir_all(&root);
}
