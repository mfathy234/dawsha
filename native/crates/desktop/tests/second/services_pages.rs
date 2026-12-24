//! Tests for the Services pages' pure rules: environment key pages, published ports, package picks, the local command draft, the
//! Performance list, the terminal panes' process ids and the saved-command store. Nothing here starts or stops a process.

use dawsha_desktop::services_pages::{
    local_command, local_with, local_without, pane_roots, remove_local_ask,
};
use dawsha_desktop::services_run_store::SettingsRunStore;
use dawsha_desktop::services_ui::{Ask, LocalDraft};
use dawsha_services::known_folder::ProjectFolder;
use dawsha_services::run_commands::{RunCustomCommand, RunOverride};
use dawsha_services::run_service::RunStore;

fn draft(name: &str, cwd: &str, shell: &str) -> LocalDraft {
    LocalDraft {
        name: name.into(),
        cwd: cwd.into(),
        shell: shell.into(),
    }
}

#[test]
fn a_local_command_refuses_a_folder_outside_the_project_or_a_windows_drive() {
    for cwd in [
        "..\\other",
        "../other",
        "C:\\Work",
        "\\\\server\\share",
        ".git",
    ] {
        assert!(
            local_command(&draft("Dev", cwd, "npm run dev"), "id").is_err(),
            "{cwd} should be refused"
        );
    }
    assert!(local_command(&draft("Dev", "apps\\web", "npm run dev"), "id").is_ok());
}

#[test]
fn saved_local_commands_are_added_at_the_end_and_removed_by_id() {
    let first = local_command(&draft("One", "", "a"), "one").expect("valid");
    let second = local_command(&draft("Two", "", "b"), "two").expect("valid");
    let saved = local_with(std::slice::from_ref(&first), second.clone());
    assert_eq!(saved, vec![first.clone(), second]);
    assert_eq!(local_without(&saved, "two"), vec![first]);
    assert_eq!(local_without(&saved, "missing").len(), 2);
}

#[test]
fn removing_a_local_command_names_it_in_the_words_and_on_the_button() {
    let command = RunCustomCommand {
        id: "local-9".into(),
        name: "API server".into(),
        cwd: ".".into(),
        shell_command: "dotnet run".into(),
    };
    match remove_local_ask(&command) {
        Ask::RemoveLocal {
            id,
            title,
            body,
            confirm,
        } => {
            assert_eq!(id, "local-9");
            assert!(title.contains("API server"));
            assert!(body.contains("API server"));
            assert_eq!(confirm, "Remove API server");
        }
        other => panic!("expected a removal confirmation, got {other:?}"),
    }
}

#[test]
fn panes_that_reported_a_process_id_become_port_owners_by_session() {
    let roots = pane_roots(vec![(7, 4321), (9, 555)]);
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0].tab_id, "7");
    assert_eq!(roots[0].pid, 4321);
    assert_eq!(roots[1].tab_id, "9");
    assert!(pane_roots(Vec::<(u64, u32)>::new()).is_empty());
}

#[test]
fn the_saved_command_store_allows_each_folder_once_and_keeps_the_overrides() {
    let store = SettingsRunStore::default();
    store.allow_folder("C:\\Work\\web");
    store.allow_folder("C:\\Work\\web");
    let projects: Vec<ProjectFolder> = store.projects();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].id, "C:\\Work\\web");

    let command = RunCustomCommand {
        id: "local-1".into(),
        name: "Dev".into(),
        cwd: ".".into(),
        shell_command: "npm run dev".into(),
    };
    let entry = RunOverride {
        project_id: "C:\\Work\\web".into(),
        folder: "C:\\Work\\web".into(),
        commands: vec![command],
    };
    store.save_overrides(vec![entry.clone()]).expect("saved");
    assert_eq!(store.overrides(), vec![entry.clone()]);
    let raw = store.saved_overrides();
    assert_eq!(raw[0]["commands"][0]["shellCommand"], "npm run dev");
    assert_eq!(
        dawsha_services::run_commands::sanitize_run_overrides(&raw),
        vec![entry]
    );
}
