use dawsha_status::{
    bridge_status, install_bridge, read_status_dir, refresh_bridge, uninstall_bridge,
    BridgeLocations, BridgeResult, BRIDGE_SCRIPT,
};
use std::collections::HashMap;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::SystemTime;

fn place(name: &str) -> (PathBuf, BridgeLocations) {
    let root = std::env::temp_dir().join(format!("dawsha-bridge-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("root");
    let at = BridgeLocations {
        settings_path: root.join("settings.json"),
        bin_dir: root.join("bin"),
        status_dir: root.join("status"),
        node_path: Some(PathBuf::from("node.exe")),
    };
    (root, at)
}

const USER: &str = "{\n\t\"zeta\": \"keep  two  spaces\",\n\t\"alpha\": 1,\n\t\"statusLine\": {\n\t\t\"type\": \"command\",\n\t\t\"command\": \"my  line\",\n\t\t\"padding\": 2\n\t}\n}\n";

#[test]
fn install_keeps_key_order_indent_and_values() {
    let (root, at) = place("order");
    std::fs::write(&at.settings_path, USER).expect("write");
    assert_eq!(install_bridge(&at), BridgeResult::Ok { note: None });
    let text = std::fs::read_to_string(&at.settings_path).expect("read");
    let zeta = text.find("\"zeta\"").expect("zeta");
    let alpha = text.find("\"alpha\"").expect("alpha");
    assert!(zeta < alpha, "keys stay in the user's order:\n{text}");
    assert!(
        text.contains("\t\"zeta\": \"keep  two  spaces\""),
        "tabs and inner spaces are kept:\n{text}"
    );
    assert!(
        text.contains("\"padding\": 2"),
        "other statusLine fields are kept"
    );
    assert!(bridge_status(&at).installed);
    assert_eq!(
        std::fs::read_to_string(root.join("settings.json.dawsha-backup")).expect("backup"),
        USER
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn uninstall_restores_the_previous_status_line() {
    let (root, at) = place("undo");
    std::fs::write(&at.settings_path, USER).expect("write");
    install_bridge(&at);
    assert_eq!(uninstall_bridge(&at), BridgeResult::Ok { note: None });
    let back: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&at.settings_path).expect("read"))
            .expect("json");
    let original: serde_json::Value = serde_json::from_str(USER).expect("json");
    assert_eq!(back, original);
    assert!(!bridge_status(&at).installed);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_status_line_changed_after_install_is_left_alone() {
    let (root, at) = place("changed");
    install_bridge(&at);
    std::fs::write(
        &at.settings_path,
        "{\"statusLine\":{\"type\":\"command\",\"command\":\"other\"}}",
    )
    .expect("write");
    match uninstall_bridge(&at) {
        BridgeResult::Ok { note } => assert!(note.is_some_and(|n| n.contains("left as it is"))),
        other => panic!("unexpected {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn broken_settings_are_not_touched() {
    let (root, at) = place("broken");
    std::fs::write(&at.settings_path, "{ not json").expect("write");
    assert!(matches!(install_bridge(&at), BridgeResult::Err { .. }));
    assert_eq!(
        std::fs::read_to_string(&at.settings_path).expect("read"),
        "{ not json"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Runs the installed script as Claude Code does. A PC without Node.js skips this; GitHub has it.
#[test]
fn the_installed_script_saves_the_reading_and_runs_the_old_line() {
    let (root, at) = place("runs");
    std::fs::write(
        &at.settings_path,
        "{\"statusLine\":{\"type\":\"command\",\"command\":\"echo my line\"}}",
    )
    .expect("write");
    assert_eq!(install_bridge(&at), BridgeResult::Ok { note: None });
    let started = Command::new("node")
        .arg(at.bin_dir.join("statusline-bridge.js"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn();
    let mut script = match started {
        Err(error) if error.kind() == ErrorKind::NotFound && std::env::var_os("CI").is_none() => {
            return;
        }
        started => started.expect("node starts"),
    };
    let sent = r#"{"session_id":"s1","context_window":{"used_percentage":42,"context_window_size":200000}}"#;
    // A script that fails to load may close its input first; its exit code tells that better.
    let _ = script
        .stdin
        .take()
        .expect("stdin")
        .write_all(sent.as_bytes());
    let ended = script.wait_with_output().expect("script ends");
    assert!(ended.status.success(), "the script failed");
    assert_eq!(String::from_utf8_lossy(&ended.stdout).trim(), "my line");
    let infos = read_status_dir(&at.status_dir, &mut HashMap::new(), SystemTime::now());
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].session_id, "s1");
    assert_eq!(infos[0].context_percent, Some(42.0));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn refresh_replaces_an_old_script_only_where_it_is_installed() {
    let (root, at) = place("refresh");
    let script = at.bin_dir.join("statusline-bridge.js");
    refresh_bridge(&at);
    assert!(!script.exists(), "nothing is installed by a refresh");
    install_bridge(&at);
    std::fs::write(&script, "cut short").expect("write");
    refresh_bridge(&at);
    assert_eq!(
        std::fs::read_to_string(&script).expect("read"),
        BRIDGE_SCRIPT
    );
    let _ = std::fs::remove_dir_all(&root);
}
