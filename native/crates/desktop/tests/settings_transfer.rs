//! Settings backup/import files remain inside isolated temporary folders.

use dawsha_desktop::settings::{Settings, Theme};
use dawsha_desktop::settings_transfer::{export_to, read_import};
use std::fs;
use std::path::PathBuf;

fn temp_folder() -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "dawsha-settings-transfer-test-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("temporary folder is created");
    folder
}

#[test]
fn exported_settings_are_previewed_and_round_trip() {
    let folder = temp_folder();
    let path = folder.join("settings.json");
    let expected = Settings {
        theme: Theme::Nord,
        notification_sound: true,
        ..Settings::default()
    };

    export_to(&path, &expected).expect("export writes to the chosen temporary folder");
    let preview = read_import(&path, &Settings::default()).expect("export validates");
    assert_eq!(preview.settings, expected);
    assert!(preview.changed.contains(&"theme".into()));
    assert!(preview.changed.contains(&"notificationSound".into()));
}

#[test]
fn imports_reject_unknown_settings_instead_of_silently_ignoring_them() {
    let folder = temp_folder();
    let path = folder.join("unknown.json");
    fs::write(
        &path,
        r#"{"app":"dawsha","kind":"settings-export","version":1,"data":{"unknownSetting":true}}"#,
    )
    .expect("test file is written to a temporary folder");
    assert!(read_import(&path, &Settings::default())
        .unwrap_err()
        .contains("unknown setting"));
}
