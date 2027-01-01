//! The window's side of the import, with made-up settings in temporary folders only.

use dawsha_desktop::data_import::Codec;
use dawsha_desktop::settings::{self, Settings};
use dawsha_migrate::{apply, scan, stage, Kind, Outcome};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn object(value: Value) -> Map<String, Value> {
    value.as_object().cloned().expect("object")
}

fn native(settings: &Settings) -> Map<String, Value> {
    object(serde_json::from_str(&settings::to_json(settings)).expect("settings"))
}

/// A project folder as this system writes it; a folder of another system is not brought in.
const SHOP: &str = if cfg!(windows) {
    r"C:\work\shop"
} else {
    "/work/shop"
};

fn released() -> Value {
    json!({
        "version": 2,
        "projects": [{"id": "p1", "name": "Shop", "folder": SHOP}],
        "workspace": {"focusedIndex": 0, "panes": [{"projectId": "p1", "activeIndex": 0,
            "tabs": [{"agent": "claude", "label": "claude"}]}]},
        "fontSize": 18,
        "scheduledRuns": [{"id": "s1", "name": "Nightly", "projectId": "p1", "agent": "claude",
            "prompt": "go", "days": [1], "hour": 2, "minute": 0}],
        "queuedPrompts": [{"id": "q1", "projectId": "p1", "name": "Next", "prompt": "go",
            "state": "queued", "createdAt": 1}],
        "fullAccess": {"claude": true, "codex": true, "agy": true},
        "agentStatus": {"agentControl": true},
        "accounts": {"nearLimit": "auto", "openTabs": "restart"},
        "remoteAccess": {"allowedEmail": "someone@example.com"}
    })
}

fn folders() -> (PathBuf, PathBuf) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "dawsha-data-import-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&root);
    let (source, native) = (root.join("released"), root.join("native"));
    fs::create_dir_all(&source).expect("source");
    fs::create_dir_all(&native).expect("native");
    fs::write(source.join("settings.json"), released().to_string()).expect("profile");
    (source, native)
}

fn import(source: &Path, native: &Path) -> Outcome {
    let found = scan(source).expect("scan");
    let staged = stage(&found, &Kind::ALL, native).expect("stage");
    apply(native, &staged, &Codec, "stamp").expect("apply")
}

fn saved(folder: &Path) -> Map<String, Value> {
    let text = fs::read_to_string(folder.join("settings.json")).expect("settings");
    object(serde_json::from_str(&text).expect("json"))
}

#[test]
fn schedules_arrive_off_and_nothing_gets_more_rights() {
    let (source, native_folder) = folders();
    import(&source, &native_folder);
    let merged = saved(&native_folder);
    let here = native(&Settings::default());
    assert_eq!(merged["scheduledRuns"][0]["enabled"], json!(false));
    assert_eq!(merged["queuedPrompts"][0]["state"], json!("failed"));
    for key in ["fullAccess", "remoteAccess", "presets"] {
        assert_eq!(merged.get(key), here.get(key), "{key}");
    }
    assert_eq!(
        merged["agentStatus"]["agentControl"],
        here["agentStatus"]["agentControl"]
    );
    assert_ne!(merged["accounts"]["nearLimit"], json!("auto"));
    assert_ne!(merged["accounts"]["openTabs"], json!("restart"));
    assert_eq!(merged["layouts"][0]["name"], json!("Open in Dawsha"));
}

#[test]
fn what_was_chosen_here_stays_and_a_second_import_changes_nothing() {
    let (source, native_folder) = folders();
    let chosen = Settings {
        font_size: 12.0,
        ..Settings::default()
    };
    fs::write(
        native_folder.join("settings.json"),
        settings::to_json(&chosen),
    )
    .expect("settings here");
    import(&source, &native_folder);
    let once = saved(&native_folder);
    assert_eq!(once["fontSize"], native(&chosen)["fontSize"]);
    assert_eq!(once["projects"].as_array().map(Vec::len), Some(1));
    assert_eq!(import(&source, &native_folder).backup, None);
    assert_eq!(saved(&native_folder), once);
}
