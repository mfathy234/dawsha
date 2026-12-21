//! Service resources: dotenv key names, Docker pinning and failure isolation (serviceResources.test.ts).

mod common;

use std::cell::RefCell;
use std::fs;
use std::sync::atomic::AtomicBool;

use common::TempTree;
use dawsha_services::error::{ServiceError, ServiceResult};
use dawsha_services::local_command::LocalCommands;
use dawsha_services::service_resources::{
    env_keys, follow_container_log, parse_containers, parse_process_lines, read_service_resources,
    CommandProcesses, ContainerLogBuffer, ProcessSource, CONTAINER_LOG_ROWS,
};

struct Scripted<F: Fn(&str, &[String]) -> ServiceResult<String>> {
    respond: F,
    calls: RefCell<Vec<(String, Vec<String>)>>,
}

impl<F: Fn(&str, &[String]) -> ServiceResult<String>> LocalCommands for Scripted<F> {
    fn run(&self, file: &str, args: &[String]) -> ServiceResult<String> {
        self.calls
            .borrow_mut()
            .push((file.to_string(), args.to_vec()));
        (self.respond)(file, args)
    }
}

fn scripted<F: Fn(&str, &[String]) -> ServiceResult<String>>(respond: F) -> Scripted<F> {
    Scripted {
        respond,
        calls: RefCell::new(Vec::new()),
    }
}

struct FakeFollow;
impl LocalCommands for FakeFollow {
    fn run(&self, _: &str, _: &[String]) -> ServiceResult<String> {
        Ok(String::new())
    }
    fn follow(
        &self,
        file: &str,
        args: &[String],
        _: &AtomicBool,
        line: &mut dyn FnMut(String),
    ) -> ServiceResult<()> {
        assert_eq!(file, "docker");
        assert_eq!(
            &args[2..],
            [
                "logs",
                "--timestamps",
                "--tail",
                "250",
                "--follow",
                "abcdef012345"
            ]
        );
        line("2026-01-01T00:00:00Z مرحبا".to_string());
        line("2026-01-01T00:00:01Z next".to_string());
        Ok(())
    }
}

#[test]
fn follows_timestamped_container_logs_and_rejects_invalid_ids() {
    let mut output = Vec::new();
    follow_container_log(
        &FakeFollow,
        "abcdef012345",
        &AtomicBool::new(false),
        &mut |line| output.push(line),
    )
    .expect("follow logs");
    assert_eq!(
        output,
        ["2026-01-01T00:00:00Z مرحبا", "2026-01-01T00:00:01Z next"]
    );
    assert!(
        follow_container_log(&FakeFollow, "bad", &AtomicBool::new(false), &mut |_| {}).is_err()
    );
}

#[test]
fn live_log_buffer_keeps_only_the_newest_two_thousand_lines() {
    let mut log = ContainerLogBuffer::default();
    for index in 0..=CONTAINER_LOG_ROWS {
        log.append(index.to_string());
    }
    assert_eq!(log.text().lines().count(), CONTAINER_LOG_ROWS);
    assert!(log.text().starts_with("1\n"));
    assert!(log.text().ends_with("2000"));
}

fn metrics_text() -> String {
    "  42  2048  1.5\n0 33 4\n42 bad 9".to_string()
}

#[test]
fn reads_only_root_dotenv_key_names_and_skips_links_and_nested_files() {
    let root = TempTree::new("res-env");
    fs::create_dir_all(root.join(".env.folder")).expect("folder");
    fs::write(root.join(".env.folder/.env"), "PRIVATE=hidden").expect("nested");
    root.link_dir(".env.link", &root.join(".env.folder"));
    fs::write(
        root.join(".env"),
        "export API_TOKEN=\"abc\nSECRET=value\"\nPORT=9000\nPORT=9001",
    )
    .expect("env");
    fs::write(
        root.join(".env.local"),
        "DB_PASSWORD=`password\nSECRET=value\n`",
    )
    .expect("local");
    let commands = scripted(|_, _| Ok(String::new()));
    let result = read_service_resources(
        Some(root.path()),
        &commands,
        &CommandProcesses {
            commands: &commands,
        },
    );
    let found: Vec<(String, Vec<String>)> = result
        .environments
        .iter()
        .map(|e| (e.file.clone(), e.keys.clone()))
        .collect();
    assert_eq!(
        found,
        vec![
            (
                ".env".to_string(),
                vec!["API_TOKEN".to_string(), "PORT".to_string()]
            ),
            (".env.local".to_string(), vec!["DB_PASSWORD".to_string()]),
        ]
    );
    assert!(result.env_error.is_none());
}

#[test]
fn dotenv_keys_follow_first_occurrence_and_multiline_quotes() {
    assert_eq!(env_keys("A=1\n# B=2\nA=3\nexport C='x'\n"), ["A", "C"]);
    assert!(env_keys("").is_empty());
}

#[test]
fn pins_docker_to_a_local_socket_and_returns_only_display_fields_and_process_metrics() {
    let commands = scripted(|file, _| {
        if file == "docker" {
            Ok("ab12\tworker\timage\tup\t8080/tcp\nbad".to_string())
        } else {
            Ok(metrics_text())
        }
    });
    let result = read_service_resources(
        None,
        &commands,
        &CommandProcesses {
            commands: &commands,
        },
    );
    assert!(result.environments.is_empty());
    assert!(result.env_error.is_some());
    assert_eq!(
        parse_containers("ab12\tworker\timage\tup\t8080/tcp\nbad").len(),
        1
    );
    assert_eq!(result.containers.len(), 1);
    assert_eq!(result.containers[0].ports, "8080/tcp");
    assert_eq!(result.processes.len(), 1);
    assert_eq!(result.processes[0].pid, 42);
    assert_eq!(result.processes[0].memory_mb, 2.0);
    assert_eq!(result.processes[0].cpu, Some(1.5));
    let calls = commands.calls.borrow();
    let docker_args = calls
        .iter()
        .find(|(file, _)| file == "docker")
        .map(|(_, args)| args.clone())
        .expect("docker call");
    assert_eq!(docker_args[0], "--host");
    assert!(
        docker_args[1].starts_with("npipe:////./pipe/") || docker_args[1].starts_with("unix:///")
    );
    assert_eq!(&docker_args[2..4], ["ps", "--format"]);
}

#[test]
fn keeps_failures_independent_and_never_sends_command_errors_to_the_renderer() {
    let commands = scripted(|_, _| Err(ServiceError::new("private-path")));
    let result = read_service_resources(
        None,
        &commands,
        &CommandProcesses {
            commands: &commands,
        },
    );
    assert!(result.docker_error.is_some());
    assert!(result.processes.is_empty());
    assert!(!format!("{:?}", result).contains("private-path"));
}

#[test]
fn process_source_failures_leave_the_other_sections_intact() {
    struct Broken;
    impl ProcessSource for Broken {
        fn processes(
            &self,
        ) -> ServiceResult<Vec<dawsha_services::service_resources::ProcessMetric>> {
            Err(ServiceError::new("no table"))
        }
    }
    let commands = scripted(|_, _| Ok(String::new()));
    let result = read_service_resources(None, &commands, &Broken);
    assert!(result.processes.is_empty());
    assert!(result.docker_error.is_none());
    assert_eq!(parse_process_lines("7 1024 0").len(), 1);
}
