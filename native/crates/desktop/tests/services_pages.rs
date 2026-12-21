//! Tests for the Services pages' pure rules: environment key pages, published ports, package picks, the local command draft, the
//! Performance list, the terminal panes' process ids and the saved-command store. Nothing here starts or stops a process.

use dawsha_desktop::services_pages::{
    env_keys, env_page_count, env_slice, keep_picks, local_command, local_with, local_without,
    pane_roots, perf_items_of, picked_packages, published_port, remove_local_ask, toggle_pick,
    ENV_BATCH,
};
use dawsha_desktop::services_run_store::SettingsRunStore;
use dawsha_desktop::services_ui::{Ask, LocalDraft};
use dawsha_services::deps_outdated::{BumpKind, OutdatedPackage};
use dawsha_services::dev_port_scan::PortsSnapshot;
use dawsha_services::dev_ports::{DevPort, ListenHost};
use dawsha_services::known_folder::ProjectFolder;
use dawsha_services::run_commands::{RunCustomCommand, RunOverride};
use dawsha_services::run_service::RunStore;
use dawsha_services::service_resources::{Container, EnvironmentFile};

fn file(name: &str, keys: &[&str]) -> EnvironmentFile {
    EnvironmentFile {
        file: name.into(),
        keys: keys.iter().map(|key| key.to_string()).collect(),
    }
}

fn package(name: &str) -> OutdatedPackage {
    OutdatedPackage {
        name: name.into(),
        current: Some("1.0.0".into()),
        wanted: None,
        latest: "2.0.0".into(),
        change: BumpKind::Major,
    }
}

fn draft(name: &str, cwd: &str, shell: &str) -> LocalDraft {
    LocalDraft {
        name: name.into(),
        cwd: cwd.into(),
        shell: shell.into(),
    }
}

fn dev_port(port: u16, pid: u32, name: &str, tab: Option<&str>) -> DevPort {
    DevPort {
        run: None,
        https: false,
        port,
        pid,
        name: name.into(),
        command: format!("{name} --port {port}"),
        started_at: Some(5_000),
        host: ListenHost::Loopback,
        tab_id: tab.map(str::to_string),
        noise: None,
    }
}

fn container(id: &str, state: &str, ports: &str) -> Container {
    Container {
        id: id.into(),
        name: format!("{id}-name"),
        image: "postgres:16".into(),
        state: state.into(),
        ports: ports.into(),
    }
}

#[test]
fn environment_keys_are_one_sorted_list_without_repeats() {
    let files = [file(".env", &["B", "A"]), file(".env.local", &["A", "C"])];
    assert_eq!(env_keys(&files), vec!["A", "B", "C"]);
    assert!(env_keys(&[]).is_empty());
}

#[test]
fn environment_keys_page_in_hundreds_and_the_last_page_shows_the_rest() {
    let keys: Vec<String> = (0..250).map(|i| format!("KEY_{i:03}")).collect();
    assert_eq!(ENV_BATCH, 100);
    assert_eq!(env_page_count(keys.len()), 3);
    assert_eq!(env_slice(&keys, 0).len(), 100);
    assert_eq!(env_slice(&keys, 2).len(), 50);
    assert_eq!(env_slice(&keys, 9), env_slice(&keys, 2));
}

#[test]
fn an_empty_key_list_still_has_one_page_and_no_rows() {
    assert_eq!(env_page_count(0), 1);
    assert!(env_slice(&[], 0).is_empty());
}

#[test]
fn the_first_published_host_port_is_read_from_docker_ports_text() {
    assert_eq!(
        published_port("0.0.0.0:8080->80/tcp, :::8080->80/tcp"),
        Some(8080)
    );
    assert_eq!(published_port("5432/tcp"), None);
    assert_eq!(published_port(""), None);
    assert_eq!(published_port("منفذ 3000->3000/tcp"), Some(3000));
}

#[test]
fn toggling_a_package_adds_it_then_drops_it() {
    let picked = toggle_pick(&[], "vite");
    assert_eq!(picked, vec!["vite"]);
    let picked = toggle_pick(&picked, "react");
    assert_eq!(picked, vec!["vite", "react"]);
    assert_eq!(toggle_pick(&picked, "vite"), vec!["react"]);
}

#[test]
fn a_new_check_drops_picks_it_no_longer_lists() {
    let listed = vec![package("react"), package("vite")];
    let kept = keep_picks(&["vite".into(), "gone".into()], &listed);
    assert_eq!(kept, vec!["vite"]);
}

#[test]
fn picked_packages_keep_the_order_the_check_listed_them_in() {
    let listed = vec![package("react"), package("vite"), package("zod")];
    let chosen = picked_packages(&listed, &["zod".into(), "react".into()]);
    let names: Vec<&str> = chosen.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["react", "zod"]);
    assert!(picked_packages(&listed, &[]).is_empty());
}

#[test]
fn a_local_command_keeps_an_arabic_name_and_runs_in_the_project_when_the_folder_is_blank() {
    let command =
        local_command(&draft("خادم التطوير", "", "npm run dev"), "local-1").expect("valid");
    assert_eq!(command.name, "خادم التطوير");
    assert_eq!(command.cwd, ".");
    assert_eq!(command.shell_command, "npm run dev");
    assert_eq!(command.id, "local-1");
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
fn a_local_command_needs_a_name_and_a_shell_command_within_their_limits() {
    assert!(local_command(&draft("   ", "", "npm run dev"), "id").is_err());
    assert!(local_command(&draft("Dev", "", "  "), "id").is_err());
    let long_name = "n".repeat(201);
    assert!(local_command(&draft(&long_name, "", "npm run dev"), "id").is_err());
    assert!(local_command(&draft(&"n".repeat(200), "", "npm run dev"), "id").is_ok());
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
fn performance_lists_each_dev_process_once_and_only_running_containers() {
    let ports = PortsSnapshot {
        at: 1,
        ports: vec![
            dev_port(3000, 10, "vite", None),
            dev_port(3001, 10, "vite", None),
            dev_port(5000, 11, "api", Some("tab-1")),
        ],
        conflicts: Vec::new(),
    };
    let containers = vec![
        container("abc123def456", "running", "0.0.0.0:5432->5432/tcp"),
        container("999888777666", "exited", ""),
    ];
    let items = perf_items_of(Some(&ports), &containers);
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].pid, Some(10));
    assert_eq!(items[0].port, Some(3000));
    assert_eq!(items[1].pid, Some(11));
    assert_eq!(items[2].container_id.as_deref(), Some("abc123def456"));
    assert_eq!(items[2].port, Some(5432));
    assert_eq!(items[2].key, "abc123def456");
}

#[test]
fn performance_with_nothing_running_lists_nothing() {
    assert!(perf_items_of(None, &[]).is_empty());
    assert!(perf_items_of(None, &[container("abc", "exited", "")]).is_empty());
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
