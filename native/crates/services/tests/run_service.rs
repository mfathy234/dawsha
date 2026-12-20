//! Run command service: detection, saved local commands, checkout binding and selection rules (runService.test.ts).

#![cfg(windows)]

mod common;

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::TempTree;
use dawsha_services::known_folder::ProjectFolder;
use dawsha_services::run_commands::RunOverride;
use dawsha_services::run_processes::{Changed, RunProcesses, RunSnapshot, RunStatus};
use dawsha_services::run_service::{RunCommandService, RunStore};
use dawsha_services::ServiceResult;
use serde_json::{json, Value};

#[derive(Default)]
struct MemoryStore {
    projects: Vec<ProjectFolder>,
    saved: Mutex<Value>,
}

impl RunStore for MemoryStore {
    fn projects(&self) -> Vec<ProjectFolder> {
        self.projects.clone()
    }
    fn saved_overrides(&self) -> Value {
        self.saved.lock().expect("lock").clone()
    }
    fn save_overrides(&self, overrides: Vec<RunOverride>) -> ServiceResult<()> {
        let value: Vec<Value> = overrides
            .into_iter()
            .map(|entry| {
                json!({
                    "projectId": entry.project_id,
                    "folder": entry.folder,
                    "commands": entry.commands.into_iter().map(|c| json!({"id": c.id, "name": c.name, "cwd": c.cwd, "shellCommand": c.shell_command})).collect::<Vec<_>>()
                })
            })
            .collect();
        *self.saved.lock().expect("lock") = Value::Array(value);
        Ok(())
    }
}

fn service_for(root: &TempTree) -> RunCommandService<MemoryStore> {
    let store = MemoryStore {
        projects: vec![ProjectFolder {
            id: "project".into(),
            folder: root.path().to_string_lossy().into_owned(),
        }],
        saved: Mutex::new(Value::Array(Vec::new())),
    };
    let changed: Changed = Arc::new(|_runs: Vec<RunSnapshot>| {});
    RunCommandService::new(store, RunProcesses::new(changed))
}

fn root_folder(root: &TempTree) -> String {
    root.path().to_string_lossy().into_owned()
}

fn wait_for_output(service: &RunCommandService<MemoryStore>, id: &str, needle: &str) -> bool {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        let found = service.list().into_iter().find(|run| run.id == id);
        if found.is_some_and(|run| run.output.contains(needle) && run.status != RunStatus::Running)
        {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn launches_only_a_selected_command_and_rejects_unknown_or_stale_selections() {
    let root = TempTree::with_files(
        "svc-select",
        &[("package.json", r#"{"scripts":{"build":"echo built"}}"#)],
    );
    let service = service_for(&root);
    let saved = json!([{ "id": "custom:hello", "name": "Hello", "cwd": ".", "shellCommand": "echo hello-from-custom" }]);
    service
        .save("project", &root_folder(&root), &saved)
        .expect("save override");
    let discovery = service
        .discover("project", &root_folder(&root), None, Some("npm"))
        .expect("discover");
    assert!(discovery.overrides.iter().any(|c| c.id == "custom:hello"));
    assert!(service
        .start("no-such-selection", "custom:hello")
        .is_err_and(|e| e.message().contains("expired")));
    assert!(service
        .start(&discovery.selection_id, "no-such-command")
        .is_err_and(|e| e.message().contains("unavailable")));
    let run = service
        .start(&discovery.selection_id, "custom:hello")
        .expect("start selected");
    assert!(wait_for_output(&service, &run.id, "hello-from-custom"));
    service.dispose();
}

#[test]
fn saves_explicit_local_shell_overrides_validates_cwd_and_lets_custom_commands_win_on_rescan() {
    let root = TempTree::with_files(
        "svc-save",
        &[
            ("package.json", r#"{"scripts":{"dev":"echo dev"}}"#),
            ("sub/readme.txt", "x"),
        ],
    );
    let service = service_for(&root);
    let folder = root_folder(&root);
    let escaping =
        json!([{ "id": "bad", "name": "Bad", "cwd": "../outside", "shellCommand": "echo bad" }]);
    assert!(service.save("project", &folder, &escaping).is_err());
    let missing = json!([{ "id": "gone", "name": "Gone", "cwd": "missing-folder", "shellCommand": "echo gone" }]);
    assert!(service.save("project", &folder, &missing).is_err());
    let good = json!([{ "id": "custom:dev", "name": "Dev", "cwd": "sub", "shellCommand": "echo custom-dev" }]);
    service
        .save("project", &folder, &good)
        .expect("save valid override");
    let rescan = service
        .discover("project", &folder, None, Some("npm"))
        .expect("rescan");
    let custom = rescan
        .commands
        .iter()
        .find(|c| c.id == "custom:dev")
        .expect("custom command");
    assert_eq!(custom.source, "Local override");
    assert_eq!(custom.shell_command.as_deref(), Some("echo custom-dev"));
}

#[test]
fn binds_a_configured_project_id_to_its_own_authorized_folder() {
    let root = TempTree::with_files("svc-bind", &[("package.json", "{}")]);
    let other = TempTree::new("svc-bind-other");
    let service = service_for(&root);
    let refused = service.target("project", &root_folder(&other));
    assert!(refused.is_err_and(|e| e.message().contains("not available")));
    let unknown = service.target("someone-else", &root_folder(&root));
    assert!(unknown.is_err_and(|e| e.message().contains("not available")));
}

#[test]
fn rejects_git_metadata_even_when_it_is_beneath_a_known_project() {
    let root = TempTree::with_files("svc-git", &[(".git/config", "[core]")]);
    let service = service_for(&root);
    let rejected = service.target("project", &root.path().join(".git").to_string_lossy());
    assert!(rejected.is_err_and(|e| e.message().contains("Git metadata")));
}

#[test]
fn rejects_unsupported_managers_and_oversized_local_command_lists() {
    let root = TempTree::with_files("svc-manager", &[("package.json", "{}")]);
    let service = service_for(&root);
    let folder = root_folder(&root);
    assert!(service
        .discover("project", &folder, None, Some("deno"))
        .is_err_and(|e| e.message().contains("supported package manager")));
    let many: Vec<Value> = (0..51)
        .map(|i| json!({ "id": format!("c{i}"), "name": "N", "cwd": ".", "shellCommand": "echo" }))
        .collect();
    assert!(service
        .save("project", &folder, &Value::Array(many))
        .is_err_and(|e| e.message().contains("at most 50")));
}
