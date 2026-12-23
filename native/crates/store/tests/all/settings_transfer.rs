use dawsha_store::settings_transfer::{
    build_transfer_data, export_settings, parse_transfer, read_settings_import, TRANSFER_MAX_BYTES,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dawsha-store-transfer-{name}-{}",
        std::process::id()
    ));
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
