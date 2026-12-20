use dawsha_store::clock::iso_utc;
use dawsha_store::settings_transfer::{
    build_envelope, build_transfer_data, export_settings, parse_transfer, read_settings_import,
    transfer_file_name, TRANSFER_MAX_BYTES,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn rich() -> Value {
    json!({
        "version": 3,
        "projects": [
            {"id": "a", "name": "Alpha", "folder": "C:\\work\\alpha", "defaultAgent": "claude", "worktreeSetup": "npm ci"},
            {"id": "b", "name": "مشروع", "folder": "C:\\work\\beta", "defaultAgent": "codex"}
        ],
        "layouts": [{"id": "l1", "name": "Morning", "panes": []}],
        "sessionsLayout": "board",
        "paletteShortcut": "Alt+Space",
        "recordings": {"enabled": true, "keepDays": 30, "maxMegabytes": 500},
        "theme": {"id": "nord", "image": {"enabled": true, "path": "C:\\Users\\me\\bg.png"}},
        "http": {"agentAccess": "ask-all", "trustedWriteEnvironments": ["local-env"]},
        "remoteAccess": {"allowedEmail": "me@example.com"},
        "fullAccess": {"claude": true},
        "workspace": {"focusedIndex": 0, "panes": []},
        "keptSessions": [{"sessionId": "sess-1"}],
        "onboardingDismissed": true
    })
}

fn wrap(data: Value) -> String {
    json!({"app": "dawsha", "kind": "settings-export", "version": 1, "exportedAt": "2026-10-15T10:00:00.000Z", "appVersion": "1.0.0", "data": data}).to_string()
}

fn parsed(data: Value) -> Value {
    match parse_transfer(&wrap(data)) {
        Ok(transfer) => Value::Object(transfer.data),
        Err(error) => panic!("unexpected error: {error}"),
    }
}

fn error_of(text: &str) -> String {
    match parse_transfer(text) {
        Ok(_) => panic!("expected a rejection"),
        Err(error) => error,
    }
}

#[test]
fn exports_only_shared_keys_and_drops_machine_state() {
    let data = build_transfer_data(&rich());
    let object = data.as_object().expect("object");
    for key in [
        "http",
        "remoteAccess",
        "fullAccess",
        "workspace",
        "keptSessions",
        "onboardingDismissed",
        "version",
    ] {
        assert!(!object.contains_key(key), "{key} must not be exported");
    }
    assert_eq!(object["sessionsLayout"], "board");
    assert_eq!(object["paletteShortcut"], "Alt+Space");
    assert_eq!(
        object["recordings"],
        json!({"enabled": true, "keepDays": 30, "maxMegabytes": 500})
    );
    assert_eq!(object["layouts"].as_array().map(Vec::len), Some(1));
    assert_eq!(object["projects"].as_array().map(Vec::len), Some(2));
    let text = data.to_string();
    for secret in [
        "me@example.com",
        "allowedEmail",
        "sess-1",
        "bg.png",
        "local-env",
    ] {
        assert!(!text.contains(secret), "{secret} must not be exported");
    }
}

#[test]
fn a_worktree_setup_command_never_travels() {
    let data = build_transfer_data(&rich());
    assert!(!data.to_string().contains("npm ci"));
    let imported =
        parsed(json!({"projects": [{"id": "a", "folder": "C:\\x", "worktreeSetup": "rm -rf ."}]}));
    assert!(!imported.to_string().contains("worktreeSetup"));
}

#[test]
fn theme_keeps_its_accent_only_when_it_has_one() {
    let with_accent = build_transfer_data(&json!({"theme": {"id": "nord", "accent": "emerald"}}));
    assert_eq!(
        with_accent["theme"],
        json!({"id": "nord", "accent": "emerald"})
    );
    let empty_accent = build_transfer_data(&json!({"theme": {"id": "nord", "accent": ""}}));
    assert_eq!(empty_accent["theme"], json!({"id": "nord"}));
}

#[test]
fn builds_a_versioned_envelope_with_utc_export_time() {
    let envelope = build_envelope(
        &rich(),
        "1.0.0",
        UNIX_EPOCH + Duration::from_secs(1_000_000_000),
    );
    assert_eq!(envelope["app"], "dawsha");
    assert_eq!(envelope["kind"], "settings-export");
    assert_eq!(envelope["version"], 1);
    assert_eq!(envelope["appVersion"], "1.0.0");
    assert_eq!(envelope["exportedAt"], "2001-09-09T01:46:40.000Z");
    assert!(envelope["data"].is_object());
}

#[test]
fn formats_the_export_time_and_the_dated_file_name() {
    assert_eq!(
        iso_utc(UNIX_EPOCH + Duration::from_millis(1_000_000_000_123)),
        "2001-09-09T01:46:40.123Z"
    );
    assert_eq!(iso_utc(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
    assert_eq!(
        transfer_file_name(UNIX_EPOCH + Duration::from_secs(1_000_000_000)),
        "dawsha-settings-2001-09-09.json"
    );
    assert_eq!(
        transfer_file_name(UNIX_EPOCH + Duration::from_secs(1_704_067_200)),
        "dawsha-settings-2024-01-01.json"
    );
}

#[test]
fn export_writes_pretty_json_that_reads_back_and_leaves_no_temporary_file() {
    let dir = temp("settings-export");
    let path = dir.join("dawsha-settings.json");
    export_settings(&path, &rich(), "1.0.0", UNIX_EPOCH + Duration::from_secs(5)).expect("export");
    let text = std::fs::read_to_string(&path).expect("read");
    assert!(text.contains("\n  \"app\": \"dawsha\""));
    let transfer = parse_transfer(&text).expect("parse");
    assert_eq!(transfer.app_version, "1.0.0");
    assert_eq!(transfer.exported_at, "1970-01-01T00:00:05.000Z");
    assert!(!dir.join("dawsha-settings.json.tmp").exists());
}

#[test]
fn round_trips_projects_and_preferences() {
    let dir = temp("settings-round-trip");
    let path = dir.join("settings.json");
    export_settings(&path, &rich(), "1.0.0", UNIX_EPOCH).expect("export");
    let transfer = read_settings_import(&path).expect("import");
    assert_eq!(transfer.data["projects"].as_array().map(Vec::len), Some(2));
    assert_eq!(transfer.data["projects"][1]["name"], "مشروع");
    assert_eq!(transfer.data["projects"][0]["folder"], "C:\\work\\alpha");
    assert_eq!(transfer.data["sessionsLayout"], "board");
}

#[test]
fn rejects_bad_json_foreign_files_wrong_kind_and_unknown_versions() {
    assert!(error_of("{nope").contains("not valid JSON"));
    assert!(error_of("[]").contains("not exported by Dawsha"));
    assert!(
        error_of(&wrap(json!({})).replace("\"dawsha\"", "\"other\""))
            .contains("not exported by Dawsha")
    );
    assert!(
        error_of(&wrap(json!({})).replace("settings-export", "transcript"))
            .contains("not a settings export")
    );
    assert!(
        error_of(&wrap(json!({})).replace("\"version\":1", "\"version\":2")).contains("version 2")
    );
    assert!(error_of(&wrap(Value::Null)).contains("no data"));
}

#[test]
fn rejects_oversize_input_before_parsing() {
    let text = "x".repeat(TRANSFER_MAX_BYTES as usize + 1);
    assert!(error_of(&text).contains("too large"));
}

#[test]
fn rejects_wrong_field_types_with_the_field_named() {
    assert!(error_of(&wrap(json!({"projects": "x"}))).contains("\"projects\" must be a list"));
    assert!(error_of(&wrap(json!({"projects": [1]}))).contains("not an object"));
    assert!(error_of(&wrap(json!({"highlights": []}))).contains("\"highlights\" must be an object"));
    assert!(error_of(&wrap(json!({"sidebarCollapsed": "yes"})))
        .contains("\"sidebarCollapsed\" must be true or false"));
    assert!(error_of(&wrap(json!({"sessionsLayout": "tiles"}))).contains("grid, board or panel"));
    assert!(error_of(&wrap(json!({"gridStyle": "wide"}))).contains("focus or tiles"));
    assert!(error_of(&wrap(json!({"sidebarWidth": "wide"})))
        .contains("\"sidebarWidth\" must be a number"));
    assert!(error_of(&wrap(json!({"theme": {"id": 3}}))).contains("\"theme.id\" must be text"));
    assert!(
        error_of(&wrap(json!({"agentStatus": {"layoutSnapshots": "on"}})))
            .contains("true or false")
    );
    assert!(error_of(&wrap(json!({"savedPrompts": "nope"})))
        .contains("\"savedPrompts\" must be a list"));
    assert!(error_of(&wrap(json!({"focusMovesSelected": "yes"})))
        .contains("\"focusMovesSelected\" must be true or false"));
}

#[test]
fn drops_unknown_keys_and_keeps_known_ones() {
    let data = parsed(json!({
        "remoteAccess": {"allowedEmail": "x@y.z"},
        "fullAccess": {"claude": true},
        "workspace": {"panes": []},
        "whatever": 1,
        "sessionsLayout": "board"
    }));
    let object = data.as_object().expect("object");
    assert_eq!(object.keys().collect::<Vec<_>>(), vec!["sessionsLayout"]);
}

#[test]
fn reads_an_import_file_and_reports_a_missing_one() {
    let dir = temp("settings-import-read");
    let path = dir.join("settings.json");
    std::fs::write(&path, wrap(json!({"sidebarWidth": 320}))).expect("write");
    assert_eq!(
        read_settings_import(&path).expect("import").data["sidebarWidth"],
        320
    );
    let missing = read_settings_import(&dir.join("nope.json"));
    assert_eq!(
        missing.err().as_deref(),
        Some("Could not read the settings file.")
    );
}

#[test]
fn rejects_an_oversize_import_file() {
    let dir = temp("settings-import-big");
    let path = dir.join("big.json");
    std::fs::write(&path, "x".repeat(TRANSFER_MAX_BYTES as usize + 1)).expect("write");
    let error = read_settings_import(&path).err().unwrap_or_default();
    assert!(error.contains("too large"));
}
