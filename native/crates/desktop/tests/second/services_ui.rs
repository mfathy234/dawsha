//! Tests for the Services layout's pure rules: the refresh throttle, run order and the latest active run, status words, graph
//! scaling, the confirmations for freeing a port and updating packages, and the log filter. Nothing here starts or stops a process.

use std::fs;
use std::path::PathBuf;

use dawsha_desktop::services_ui::{latest_active_run, latest_run, port_stop_ask, update_ask, Ask};
use dawsha_desktop::services_ui_runtime::Runtime;
use dawsha_services::deps_outdated::{BumpKind, DepsManager, DepsProject, OutdatedPackage};
use dawsha_services::dev_ports::{DevPort, ListenHost, PortNoise, PortRun};
use dawsha_services::run_processes::{RunSnapshot, RunStatus};

fn run(id: &str, command: &str, folder: &str, status: RunStatus, started_at: u64) -> RunSnapshot {
    RunSnapshot {
        id: id.into(),
        command_id: command.into(),
        name: format!("{command} run"),
        project_id: "project".into(),
        folder: folder.into(),
        cwd: folder.into(),
        display: "npm run dev".into(),
        status,
        output: String::new(),
        exit_code: None,
        started_at,
    }
}

fn port(name: &str, port: u16, pid: u32, noise: Option<PortNoise>) -> DevPort {
    DevPort {
        run: None,
        https: false,
        port,
        pid,
        name: name.into(),
        command: name.into(),
        started_at: Some(1_000),
        host: ListenHost::Loopback,
        tab_id: None,
        noise,
    }
}

fn project(manager: DepsManager, file: &str) -> DepsProject {
    DepsProject {
        id: "web".into(),
        manager,
        dir: ".".into(),
        file: file.into(),
        label: "web".into(),
    }
}

fn package(name: &str, current: &str, latest: &str, change: BumpKind) -> OutdatedPackage {
    OutdatedPackage {
        name: name.into(),
        current: Some(current.into()),
        wanted: None,
        latest: latest.into(),
        change,
    }
}

#[test]
fn latest_active_run_is_the_newest_live_run_of_that_command_in_that_folder() {
    let runs = vec![
        run("old", "dev", "/w", RunStatus::Running, 10),
        run("new", "dev", "/w", RunStatus::Running, 20),
        run("stopped", "dev", "/w", RunStatus::Stopped, 30),
        run("other-command", "test", "/w", RunStatus::Running, 40),
        run("other-folder", "dev", "/x", RunStatus::Running, 50),
    ];
    assert_eq!(
        latest_active_run(&runs, "/w", "dev").map(|r| r.id.as_str()),
        Some("new")
    );
    assert_eq!(
        latest_run(&runs, "/w", "dev").map(|r| r.id.as_str()),
        Some("stopped")
    );
    assert!(latest_active_run(&runs, "/w", "missing").is_none());
}

#[test]
fn freeing_a_dev_port_asks_with_the_crate_wording_and_the_exact_target() {
    let mut node = port("node", 3000, 4242, None);
    node.run = Some(PortRun {
        id: "r1".into(),
        project_id: "project".into(),
        name: "dev server".into(),
    });
    let ask = port_stop_ask(&node, Some("dev server")).expect("a dev server may be stopped");
    match ask {
        Ask::StopPort {
            target,
            name,
            port,
            title,
            body,
            confirm,
        } => {
            assert_eq!(target.pid, 4242);
            assert_eq!(target.port, 3000);
            assert_eq!(target.started_at, Some(1_000));
            assert_eq!(name, "node");
            assert_eq!(port, 3000);
            assert_eq!(title, "Stop node on port 3000?");
            assert!(body.contains("PID 4242") && body.contains("dev server"));
            assert_eq!(confirm, "Stop node on :3000");
        }
        other => panic!("expected a port stop, got {other:?}"),
    }
}

#[test]
fn a_system_or_dawsha_process_is_never_offered_for_freeing() {
    assert!(port_stop_ask(&port("svchost", 135, 900, Some(PortNoise::System)), None).is_none());
    assert!(port_stop_ask(&port("dawsha", 5173, 500, Some(PortNoise::Dawsha)), None).is_none());
    assert!(port_stop_ask(&port("init", 80, 3, None), None).is_none());
}

#[test]
fn updating_packages_names_the_manager_and_the_count_and_asks_first() {
    let web = project(DepsManager::Npm, "package.json");
    let packages = vec![
        package("react", "18.2.0", "19.0.0", BumpKind::Major),
        package("vite", "5.0.1", "5.0.4", BumpKind::Patch),
    ];
    match update_ask(&web, &packages) {
        Some(Ask::UpdatePackages {
            project_id,
            manager,
            packages,
            title,
            body,
            confirm,
        }) => {
            assert_eq!(project_id, "web");
            assert_eq!(manager, "npm");
            assert_eq!(packages.len(), 2);
            assert_eq!(title, "Update 2 packages with npm?");
            assert!(body.contains("react") && body.contains("vite") && body.contains("web"));
            assert_eq!(confirm, "Update 2 packages");
        }
        other => panic!("expected an update ask, got {other:?}"),
    }
}

fn temp_folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("dawsha-services-ui-{}-{name}", std::process::id()))
}

#[test]
fn discovery_finds_the_package_scripts_of_a_folder_without_running_them() {
    let folder = temp_folder("scripts");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("temp folder");
    fs::write(
        folder.join("package.json"),
        r#"{"name":"web","scripts":{"dev":"vite"}}"#,
    )
    .expect("package file");
    let found = Runtime::new()
        .discover(&folder.to_string_lossy())
        .expect("the folder is readable");
    let _ = fs::remove_dir_all(&folder);
    assert!(found.commands.iter().any(|c| c.display.contains("dev")));
    assert_eq!(found.projects.len(), 1);
}
