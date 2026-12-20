use dawsha_status::{
    bridge_status, install_bridge, uninstall_bridge, BridgeLocations, BridgeResult, BRIDGE_SCRIPT,
};
use std::path::PathBuf;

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
fn install_without_settings_creates_them_and_uninstall_removes_the_line() {
    let (root, at) = place("fresh");
    install_bridge(&at);
    assert!(bridge_status(&at).installed);
    assert!(!root.join("settings.json.dawsha-backup").exists());
    uninstall_bridge(&at);
    let back: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&at.settings_path).expect("read"))
            .expect("json");
    assert!(back.get("statusLine").is_none());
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

#[test]
fn the_script_is_the_electron_one_and_missing_node_is_refused() {
    assert!(BRIDGE_SCRIPT.starts_with("'use strict'\nconst fs = require('fs')"));
    assert!(BRIDGE_SCRIPT.contains("function readConfig()"));
    let (root, mut at) = place("node");
    at.node_path = None;
    assert!(
        matches!(install_bridge(&at), BridgeResult::Err { error } if error.contains("Node.js"))
    );
    let _ = std::fs::remove_dir_all(&root);
}
