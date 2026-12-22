//! The run service with a fake spawner: a saved custom configuration starts, its output is kept, it finishes, and a bad folder is refused. No process is started.

mod common;

use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::{folder_text, temp_folder};
use dawsha_debug::breakpoints::BreakpointStore;
use dawsha_debug::build_lane::BuildLane;
use dawsha_debug::config_file::RUN_FILE;
use dawsha_debug::configs::save_config;
use dawsha_debug::dap::launcher::AdapterSpec;
use dawsha_debug::dap::launcher::{Adapter, AdapterOpener};
use dawsha_debug::model::{
    AppStatus, CustomConfigInput, DebugEvent, PortOwner, RunMode, RunOptions, RunOutcome,
};
use dawsha_debug::run_service::io::{RunChild, Spawner};
use dawsha_debug::run_service::{PortsPort, RunDeps, RunService};
use dawsha_debug::sessions::DebugSessions;
use dawsha_debug::toolchain::download::FileFetcher;
use dawsha_debug::toolchain::quarantine::system_xattr;
use dawsha_debug::toolchain::{ToolchainOptions, ToolchainService};
use dawsha_debug::DebugResult;
use dawsha_services::run_launch::LaunchSpec;

struct SilentChild {
    output: Option<Cursor<Vec<u8>>>,
}

impl RunChild for SilentChild {
    fn pid(&self) -> Option<u32> {
        None
    }

    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.output
            .take()
            .map(|cursor| Box::new(cursor) as Box<dyn Read + Send>)
    }

    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        None
    }

    fn wait(&mut self) -> Option<i32> {
        Some(0)
    }
}

struct FakeSpawner {
    launched: Mutex<Vec<String>>,
}

impl Spawner for FakeSpawner {
    fn spawn(
        &self,
        spec: &LaunchSpec,
        _cwd: &Path,
        _env: &[(String, String)],
    ) -> std::io::Result<Box<dyn RunChild>> {
        self.launched
            .lock()
            .expect("launched")
            .push(format!("{spec:?}"));
        Ok(Box::new(SilentChild {
            output: Some(Cursor::new("مرحبا من التطبيق\n".as_bytes().to_vec())),
        }))
    }
}

struct NoPorts;

impl PortsPort for NoPorts {
    fn owner(&self, _port: u16) -> Option<PortOwner> {
        None
    }

    fn stop(&self, _pid: u32, _port: u16) -> bool {
        false
    }
}

struct RecordingPorts(Arc<Mutex<Vec<(u32, u16)>>>);

impl PortsPort for RecordingPorts {
    fn owner(&self, _port: u16) -> Option<PortOwner> {
        None
    }

    fn stop(&self, pid: u32, port: u16) -> bool {
        self.0.lock().expect("stopped owners").push((pid, port));
        true
    }
}

struct NoAdapters;

impl AdapterOpener for NoAdapters {
    fn open(&self, _spec: &AdapterSpec) -> DebugResult<Adapter> {
        Err(dawsha_debug::ServiceError::new("no adapter in this test"))
    }
}

fn service(root: &Path, events: Arc<Mutex<Vec<DebugEvent>>>) -> RunService {
    service_with_ports(root, events, Arc::new(NoPorts))
}

fn service_with_ports(
    root: &Path,
    events: Arc<Mutex<Vec<DebugEvent>>>,
    ports: Arc<dyn PortsPort>,
) -> RunService {
    let sink = Arc::clone(&events);
    let emit: Arc<dyn Fn(DebugEvent) + Send + Sync> =
        Arc::new(move |event| sink.lock().expect("events").push(event));
    let toolchain = ToolchainService::new(ToolchainOptions {
        dir: root.join("toolchains"),
        fetcher: Arc::new(FileFetcher),
        platform: "win32".into(),
        arch: "x64".into(),
        dotnet_runtimes: Arc::new(Vec::new),
        fake_installed: false,
        fake_sharpdbg: None,
        emit: Arc::clone(&emit),
        xattr: Arc::new(system_xattr),
    });
    let store = Arc::new(BreakpointStore::new(root.join("breakpoints.json")));
    let sessions = Arc::new(DebugSessions::new(Arc::new(NoAdapters), store));
    RunService::new(RunDeps {
        emit,
        toolchain: Arc::new(toolchain),
        sessions,
        opener: Arc::new(NoAdapters),
        ports,
        trust: None,
        spawner: Arc::new(FakeSpawner {
            launched: Mutex::new(Vec::new()),
        }),
        killer: Arc::new(|_| Ok(())),
        lane: BuildLane::new(),
        fake_adapter: None,
        early_exit: Duration::from_millis(50),
    })
}

#[test]
fn stopping_a_port_owner_sends_the_confirmed_process_and_port_to_the_owner_service() {
    let root = temp_folder("run-service-port-owner");
    let stopped = Arc::new(Mutex::new(Vec::new()));
    let runs = service_with_ports(
        &root,
        Arc::new(Mutex::new(Vec::new())),
        Arc::new(RecordingPorts(Arc::clone(&stopped))),
    );

    assert!(runs.stop_port_owner(1234, 5173));
    assert_eq!(*stopped.lock().expect("stopped owners"), vec![(1234, 5173)]);
}

fn custom(name: &str) -> CustomConfigInput {
    CustomConfigInput {
        id: None,
        name: name.to_string(),
        command: "echo hello".to_string(),
        args: String::new(),
        cwd: ".".to_string(),
        env: Vec::new(),
        url: None,
    }
}

#[test]
fn saved_configuration_runs_and_its_output_is_kept() {
    let root = temp_folder("run-service-ok");
    let folder = folder_text(&root);
    let id = save_config(&folder, &custom("خدمة")).expect("save");
    assert!(root.join(RUN_FILE).is_file());
    let events = Arc::new(Mutex::new(Vec::new()));
    let runs = service(&root, Arc::clone(&events));
    let app = match runs.run(&folder, &id, RunMode::Run, RunOptions::default()) {
        RunOutcome::Ok(app) => app,
        other => panic!("expected a started app, got {other:?}"),
    };
    assert_eq!(app.config_id, id);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let finished = runs
            .list()
            .into_iter()
            .find(|item| item.id == app.id)
            .map(|item| item.status == AppStatus::Exited)
            .unwrap_or(false);
        if finished || Instant::now() > deadline {
            assert!(finished, "the app should have exited");
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let (output, seq) = runs.output(&app.id);
    assert!(output.contains("مرحبا من التطبيق"));
    assert!(seq > 0);
}

#[test]
fn unknown_configuration_is_refused_with_a_message() {
    let root = temp_folder("run-service-unknown");
    let folder = folder_text(&root);
    let runs = service(&root, Arc::new(Mutex::new(Vec::new())));
    match runs.run(
        &folder,
        "custom#missing-000000",
        RunMode::Run,
        RunOptions::default(),
    ) {
        RunOutcome::Error(message) => assert!(message.contains("no longer there")),
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn missing_folder_is_refused() {
    let root = temp_folder("run-service-missing");
    let runs = service(&root, Arc::new(Mutex::new(Vec::new())));
    let gone = folder_text(&root.join("not-there"));
    assert!(matches!(
        runs.run(&gone, "x", RunMode::Run, RunOptions::default()),
        RunOutcome::Error(_)
    ));
}

#[test]
fn source_save_marks_only_debugged_apps_for_restart() {
    let root = temp_folder("run-service-save");
    let folder = folder_text(&root);
    let runs = service(&root, Arc::new(Mutex::new(Vec::new())));
    runs.file_saved(&folder, "src/Program.cs");
    assert!(runs.list().is_empty());
}

#[test]
fn stop_marks_a_running_app_as_exited() {
    let root = temp_folder("run-service-stop");
    let folder = folder_text(&root);
    let id = save_config(&folder, &custom("Stop target")).expect("save");
    let runs = service(&root, Arc::new(Mutex::new(Vec::new())));
    let app = match runs.run(&folder, &id, RunMode::Run, RunOptions::default()) {
        RunOutcome::Ok(app) => app,
        other => panic!("expected a started app, got {other:?}"),
    };
    runs.stop(&app.id).expect("stop");
    assert!(runs
        .list()
        .iter()
        .any(|item| item.id == app.id && item.status == AppStatus::Exited));
}

#[test]
fn stop_all_finishes_every_app_in_the_requested_project() {
    let root = temp_folder("run-service-stop-all");
    let folder = folder_text(&root);
    let id = save_config(&folder, &custom("Stop all targets")).expect("save");
    let runs = service(&root, Arc::new(Mutex::new(Vec::new())));
    let first = runs.run(&folder, &id, RunMode::Run, RunOptions::default());
    let second = runs.run(&folder, &id, RunMode::Run, RunOptions::default());
    assert!(matches!(first, RunOutcome::Ok(_)));
    assert!(matches!(second, RunOutcome::Ok(_)));

    runs.stop_all(&folder);

    assert!(runs.list().iter().all(|app| {
        app.folder != folder || matches!(app.status, AppStatus::Exited | AppStatus::Failed)
    }));
}

#[test]
fn restart_starts_the_same_configuration_again() {
    let root = temp_folder("run-service-restart");
    let folder = folder_text(&root);
    let id = save_config(&folder, &custom("Restart target")).expect("save");
    let runs = service(&root, Arc::new(Mutex::new(Vec::new())));
    let first = match runs.run(&folder, &id, RunMode::Run, RunOptions::default()) {
        RunOutcome::Ok(app) => app,
        other => panic!("expected a started app, got {other:?}"),
    };
    let restarted = match runs.restart(&first.id) {
        RunOutcome::Ok(app) => app,
        other => panic!("expected a restarted app, got {other:?}"),
    };
    assert_ne!(first.id, restarted.id);
    assert_eq!(restarted.config_id, id);
}
