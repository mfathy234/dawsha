//! Tests for the Services layout's pure rules: the refresh throttle, run order and the latest active run, status words, graph
//! scaling, the confirmations for freeing a port and updating packages, and the log filter. Nothing here starts or stops a process.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use dawsha_desktop::services_ui::{
    bump_label, due, graph_lines, latest_active_run, latest_run, log_rows, ordered_runs,
    port_stop_ask, status_word, update_ask, Ask, CPU_STEP,
};
use dawsha_desktop::services_ui_runtime::Runtime;
use dawsha_services::deps_outdated::{BumpKind, DepsManager, DepsProject, OutdatedPackage};
use dawsha_services::dev_ports::{DevPort, ListenHost, PortNoise, PortRun};
use dawsha_services::run_processes::{RunSnapshot, RunStatus};
use dawsha_services::service_history::ResourceSample;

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

fn sample(at: i64, cpu: Option<f64>, memory_mb: f64) -> ResourceSample {
    ResourceSample { at, cpu, memory_mb }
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
fn throttle_waits_for_the_moment_and_never_overlaps() {
    let now = Instant::now();
    assert!(due(None, now, false));
    assert!(!due(Some(now + Duration::from_secs(1)), now, false));
    assert!(due(Some(now), now, false));
    assert!(!due(None, now, true));
}

#[test]
fn runs_are_ordered_oldest_first_with_ties_broken_by_id() {
    let runs = vec![
        run("c", "dev", "/w", RunStatus::Running, 30),
        run("b", "dev", "/w", RunStatus::Stopped, 10),
        run("a", "dev", "/w", RunStatus::Stopped, 10),
    ];
    let ids: Vec<String> = ordered_runs(&runs).into_iter().map(|r| r.id).collect();
    assert_eq!(ids, vec!["a", "b", "c"]);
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
fn status_words_are_lower_case_as_the_electron_window_shows_them() {
    assert_eq!(status_word(RunStatus::Running), "running");
    assert_eq!(status_word(RunStatus::Stopping), "stopping");
    assert_eq!(status_word(RunStatus::Stopped), "stopped");
    assert_eq!(status_word(RunStatus::Exited), "exited");
    assert_eq!(status_word(RunStatus::Failed), "failed");
}

#[test]
fn an_empty_history_draws_no_lines_and_keeps_the_step_as_ceiling() {
    let lines = graph_lines(&[], 200.0, 100.0);
    assert!(lines.cpu.is_empty());
    assert!(lines.memory.is_empty());
    assert_eq!(lines.cpu_ceiling, CPU_STEP);
}

#[test]
fn graph_points_run_left_to_right_with_the_newest_on_the_right_edge() {
    let samples = vec![
        sample(1, Some(0.0), 0.0),
        sample(2, Some(50.0), 100.0),
        sample(3, Some(100.0), 200.0),
    ];
    let lines = graph_lines(&samples, 200.0, 100.0);
    assert_eq!(lines.cpu.len(), 3);
    let (first_x, _) = lines.cpu[0];
    let (last_x, last_y) = lines.cpu[2];
    assert!(first_x < last_x);
    assert_eq!(last_x, 200.0);
    assert!((0.0..=100.0).contains(&last_y));
    assert!(lines.cpu_ceiling >= 100.0);
    assert!(lines.memory_ceiling >= 200.0);
}

#[test]
fn a_missing_cpu_reading_is_drawn_on_the_floor() {
    let lines = graph_lines(&[sample(1, None, 10.0), sample(2, None, 20.0)], 100.0, 50.0);
    assert_eq!(
        lines.cpu.iter().map(|(_, y)| *y).collect::<Vec<_>>(),
        vec![50.0, 50.0]
    );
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

#[test]
fn nothing_to_update_asks_nothing() {
    assert!(update_ask(&project(DepsManager::Npm, "package.json"), &[]).is_none());
}

#[test]
fn bump_labels_mark_a_major_move_as_risky() {
    assert_eq!(bump_label(BumpKind::Major), "Major, may break");
    assert_eq!(bump_label(BumpKind::Minor), "Minor");
    assert_eq!(bump_label(BumpKind::Patch), "Patch");
    assert_eq!(bump_label(BumpKind::Other), "Other");
}

#[test]
fn the_log_follows_the_selected_run_and_filters_by_text_and_level() {
    let mut first = run("r1", "dev", "/w", RunStatus::Running, 1);
    first.output = "server ready\nError: port busy\nمرحبا بالعالم\n".into();
    let mut second = run("r2", "test", "/w", RunStatus::Running, 2);
    second.output = "tests passed\n".into();
    let runs = vec![first, second];
    let only_first = log_rows(&runs, Some("r1"), "", "");
    assert!(only_first.iter().all(|row| row.name == "dev run"));
    assert!(only_first.iter().any(|row| row.message.contains("مرحبا")));
    let errors = log_rows(&runs, None, "", "error");
    assert!(errors.iter().all(|row| row.level == "error"));
    assert_eq!(log_rows(&runs, None, "passed", "").len(), 1);
    assert!(log_rows(&runs, None, "nothing matches this", "").is_empty());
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

#[test]
fn discovery_refuses_a_folder_that_does_not_exist() {
    let missing = temp_folder("missing");
    let _ = fs::remove_dir_all(&missing);
    let error = Runtime::new()
        .discover(&missing.to_string_lossy())
        .expect_err("no such folder");
    assert!(!error.message().is_empty());
}
