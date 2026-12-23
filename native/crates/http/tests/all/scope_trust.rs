//! One workspace never receives another's secrets, and scripts run only as the person trusted them.

use dawsha_http::{
    add_trust, machine_file, script_trust, ScriptTrust, SecretProvider, WorkspaceSecrets,
};
use serde_json::json;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;

#[derive(Default)]
struct MemorySecrets(RefCell<BTreeMap<(String, String), String>>);

impl SecretProvider for MemorySecrets {
    fn get(&self, scope: &str, key: &str) -> Result<Option<String>, String> {
        Ok(self
            .0
            .borrow()
            .get(&(scope.to_owned(), key.to_owned()))
            .cloned())
    }

    fn set(&self, scope: &str, key: &str, value: &str) -> Result<(), String> {
        self.0
            .borrow_mut()
            .insert((scope.to_owned(), key.to_owned()), value.to_owned());
        Ok(())
    }
}

#[test]
fn a_project_cannot_read_another_workspaces_secret_or_an_old_shared_one() {
    let store = MemorySecrets::default();
    store.set("globals", "token", "old-value").expect("saved");
    let first = WorkspaceSecrets::new(&store, Some("C:\\work\\first"));
    let second = WorkspaceSecrets::new(&store, Some("C:\\work\\second"));
    assert_eq!(first.get("globals", "token"), Ok(None));
    first.set("globals", "token", "first-value").expect("saved");
    assert_eq!(second.get("globals", "token"), Ok(None));
    let personal = WorkspaceSecrets::new(&store, None);
    assert_eq!(
        personal.get("globals", "token"),
        Ok(Some("old-value".to_owned()))
    );
}

#[test]
fn the_old_shared_machine_file_moves_to_the_personal_workspace_only() {
    let data = std::env::temp_dir().join(format!("dawsha-http-scope-{}", crate::support::unique()));
    let _ = fs::remove_dir_all(&data);
    fs::create_dir_all(&data).expect("folder");
    fs::write(data.join("http-machine.json"), "old").expect("old file");
    let project = machine_file(&data, Some("C:\\work\\first"));
    assert!(!project.exists());
    let personal = machine_file(&data, None);
    assert_ne!(project, personal);
    assert_eq!(fs::read_to_string(personal).expect("moved"), "old");
    let _ = fs::remove_dir_all(data);
}

#[test]
fn changed_scripts_ask_again() {
    let request = json!({"id":"r","scripts":{"preRequest":"one()","postResponse":""}});
    let mut workspace = json!({"trustedScripts": [], "collections": [{"id":"c","name":"Demo",
        "scripts":{"preRequest":"","postResponse":""},"folders":{},"order":["r"],
        "requests":{"r": request}}]});
    let ScriptTrust::Ask { entry, .. } = script_trust(&workspace, Some("c"), &request) else {
        panic!("untrusted scripts must be asked about");
    };
    add_trust(&mut workspace["trustedScripts"], &entry);
    assert_eq!(
        script_trust(&workspace, Some("c"), &request),
        ScriptTrust::Run
    );
    let mut changed = request.clone();
    changed["scripts"]["preRequest"] = json!("two()");
    assert!(matches!(
        script_trust(&workspace, Some("c"), &changed),
        ScriptTrust::Ask { .. }
    ));
}
