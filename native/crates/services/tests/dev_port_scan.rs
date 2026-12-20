//! The dev-port scanner with fake listeners, process table and clock: caching, table rereads, conflicts, and the stop rules (main/devPorts.ts and tests/unit/devPorts.test.ts).

use std::sync::{Arc, Mutex};

use dawsha_services::dev_port_scan::{
    system_listeners, DevPorts, DevPortsDeps, StopTarget, TreeKiller, INVALID_REQUEST,
    PROCESS_CHANGED,
};
use dawsha_services::dev_ports::{ListenHost, Listener, PtyRoot};
use dawsha_services::error::{ServiceError, ServiceResult};
use dawsha_services::process_sample::TableRow;
use dawsha_services::run_processes::PortRoot;

#[derive(Default)]
struct Killer {
    killed: Mutex<Vec<u32>>,
    fail_with: Option<String>,
}

impl TreeKiller for Killer {
    fn kill_tree(&self, pid: u32) -> ServiceResult<()> {
        self.killed.lock().expect("killer lock").push(pid);
        match &self.fail_with {
            Some(message) => Err(ServiceError::new(message.clone())),
            None => Ok(()),
        }
    }
}

#[derive(Clone)]
struct Fake {
    listeners: Arc<Mutex<Vec<Listener>>>,
    processes: Arc<Mutex<Vec<TableRow>>>,
    table_reads: Arc<Mutex<usize>>,
    listener_reads: Arc<Mutex<usize>>,
    clock: Arc<Mutex<i64>>,
    roots: Arc<Mutex<Vec<PtyRoot>>>,
}

impl Fake {
    fn new(listeners: Vec<Listener>, processes: Vec<TableRow>) -> Self {
        Self {
            listeners: Arc::new(Mutex::new(listeners)),
            processes: Arc::new(Mutex::new(processes)),
            table_reads: Arc::new(Mutex::new(0)),
            listener_reads: Arc::new(Mutex::new(0)),
            clock: Arc::new(Mutex::new(1_000_000)),
            roots: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn scanner(&self, self_pid: u32, self_parent_pid: Option<u32>) -> DevPorts {
        let listeners = self.listeners.clone();
        let listener_reads = self.listener_reads.clone();
        let processes = self.processes.clone();
        let table_reads = self.table_reads.clone();
        let clock = self.clock.clone();
        let roots = self.roots.clone();
        DevPorts::new(DevPortsDeps {
            listeners: Box::new(move || {
                *listener_reads.lock().expect("reads") += 1;
                Ok(listeners.lock().expect("listeners").clone())
            }),
            processes: Box::new(move || {
                *table_reads.lock().expect("reads") += 1;
                Ok(processes.lock().expect("processes").clone())
            }),
            context: Box::new(move || {
                let runs: Vec<PortRoot> = Vec::new();
                (roots.lock().expect("roots").clone(), runs)
            }),
            now: Box::new(move || *clock.lock().expect("clock")),
            self_pid,
            self_parent_pid,
        })
    }

    fn advance(&self, ms: i64) {
        *self.clock.lock().expect("clock") += ms;
    }
}

fn proc(pid: u32, ppid: u32, name: &str, command: &str, started_at: Option<i64>) -> TableRow {
    TableRow {
        pid,
        ppid,
        name: name.into(),
        command: command.into(),
        started_at,
        memory_bytes: 0.0,
        cpu_ms: None,
    }
}

fn listener(port: u16, pid: u32) -> Listener {
    Listener {
        port,
        pid,
        host: ListenHost::Loopback,
    }
}

fn target(pid: u32, port: u16, started_at: Option<i64>) -> StopTarget {
    StopTarget {
        pid,
        port,
        started_at,
    }
}

#[test]
fn a_repeat_inside_two_seconds_reuses_the_answer() {
    let fake = Fake::new(
        vec![listener(5173, 40)],
        vec![proc(40, 1, "node", "node vite.js", Some(1))],
    );
    let scanner = fake.scanner(1, None);
    assert!(scanner.read(false).is_ok());
    fake.advance(1000);
    assert!(scanner.read(false).is_ok());
    assert_eq!(*fake.listener_reads.lock().expect("reads"), 1);
    fake.advance(1500);
    assert!(scanner.read(false).is_ok());
    assert_eq!(*fake.listener_reads.lock().expect("reads"), 2);
}

#[test]
fn an_unknown_pid_does_not_reread_the_table_until_the_retry_window() {
    let fake = Fake::new(
        vec![listener(5173, 40), listener(5174, 500)],
        vec![proc(40, 1, "node", "node", Some(1))],
    );
    let scanner = fake.scanner(1, None);
    scanner.read(true).expect("first scan");
    assert_eq!(*fake.table_reads.lock().expect("reads"), 1);
    fake.advance(3000);
    scanner.read(true).expect("second scan");
    fake.advance(3000);
    scanner.read(true).expect("third scan");
    assert_eq!(*fake.table_reads.lock().expect("reads"), 1);
    fake.advance(15_000);
    scanner.read(true).expect("fourth scan");
    assert_eq!(*fake.table_reads.lock().expect("reads"), 2);
}

#[test]
fn a_new_unknown_pid_rereads_the_table_at_once() {
    let fake = Fake::new(
        vec![listener(5173, 40)],
        vec![proc(40, 1, "node", "node", Some(1))],
    );
    let scanner = fake.scanner(1, None);
    scanner.read(true).expect("first scan");
    fake.listeners
        .lock()
        .expect("listeners")
        .push(listener(5175, 600));
    fake.advance(1000);
    scanner.read(true).expect("second scan");
    assert_eq!(*fake.table_reads.lock().expect("reads"), 2);
}

#[test]
fn a_note_from_a_terminal_becomes_a_conflict_while_the_port_is_held() {
    let fake = Fake::new(
        vec![listener(5173, 40)],
        vec![
            proc(20, 1, "cmd", "cmd", Some(1)),
            proc(40, 20, "node", "node", Some(2)),
        ],
    );
    fake.roots.lock().expect("roots").extend([
        PtyRoot {
            tab_id: "a".into(),
            pid: 20,
        },
        PtyRoot {
            tab_id: "b".into(),
            pid: 99,
        },
    ]);
    let scanner = fake.scanner(1, None);
    scanner.note_output("b", "Port 5173 is already in use");
    let snapshot = scanner.read(true).expect("scan");
    assert_eq!(snapshot.conflicts.len(), 1);
    assert_eq!(snapshot.conflicts[0].holder_pid, 40);
}

#[test]
fn stop_ends_the_confirmed_owner_only() {
    let fake = Fake::new(
        vec![listener(5173, 40)],
        vec![proc(40, 1, "node", "node vite.js", Some(1000))],
    );
    let scanner = fake.scanner(100, Some(99));
    let killer = Killer::default();
    scanner
        .stop(target(40, 5173, Some(1000)), &killer)
        .expect("stop");
    assert_eq!(*killer.killed.lock().expect("killed"), vec![40]);
}

#[test]
fn stop_refuses_a_process_whose_start_time_changed() {
    let fake = Fake::new(
        vec![listener(5173, 40)],
        vec![proc(40, 1, "node", "node", Some(2000))],
    );
    let scanner = fake.scanner(100, Some(99));
    let killer = Killer::default();
    assert_eq!(
        scanner.stop(target(40, 5173, Some(1000)), &killer),
        Err(PROCESS_CHANGED.to_string())
    );
    assert_eq!(
        scanner.stop(target(40, 5173, None), &killer),
        Err(PROCESS_CHANGED.to_string())
    );
    assert!(killer.killed.lock().expect("killed").is_empty());
}

#[test]
fn stop_refuses_dawsha_and_every_ancestor_of_it() {
    let processes = vec![
        proc(98, 1, "launcher", "launcher", Some(1)),
        proc(99, 98, "shell", "shell", Some(2)),
        proc(100, 99, "Dawsha", "Dawsha", Some(3)),
        proc(55, 1, "node", "node app.js", Some(4)),
    ];
    let fake = Fake::new(
        vec![
            listener(6000, 100),
            listener(6001, 98),
            listener(6002, 99),
            listener(6003, 55),
        ],
        processes,
    );
    let scanner = fake.scanner(100, Some(99));
    let killer = Killer::default();
    for (pid, port, started) in [(100, 6000, 3), (98, 6001, 1), (99, 6002, 2)] {
        assert!(scanner
            .stop(target(pid, port, Some(started)), &killer)
            .is_err());
    }
    assert!(killer.killed.lock().expect("killed").is_empty());
    assert!(scanner.stop(target(55, 6003, Some(4)), &killer).is_ok());
    assert_eq!(*killer.killed.lock().expect("killed"), vec![55]);
}

#[test]
fn stop_refuses_system_noise() {
    let fake = Fake::new(
        vec![Listener {
            port: 80,
            pid: 40,
            host: ListenHost::Any,
        }],
        vec![proc(40, 1, "nginx", "nginx", Some(1))],
    );
    let scanner = fake.scanner(100, None);
    let killer = Killer::default();
    assert!(scanner.stop(target(40, 80, Some(1)), &killer).is_err());
    assert!(killer.killed.lock().expect("killed").is_empty());
}

#[test]
fn stop_validates_the_request_before_reading_anything() {
    let fake = Fake::new(
        vec![listener(5173, 40)],
        vec![proc(40, 1, "node", "node", Some(1))],
    );
    let scanner = fake.scanner(100, None);
    let killer = Killer::default();
    for bad in [
        target(0, 5173, None),
        target(40, 0, None),
        target(2_147_483_648, 5173, None),
    ] {
        assert_eq!(scanner.stop(bad, &killer), Err(INVALID_REQUEST.to_string()));
    }
    assert_eq!(*fake.listener_reads.lock().expect("reads"), 0);
}

#[test]
fn stop_reports_a_port_that_is_no_longer_listed() {
    let fake = Fake::new(
        vec![listener(5173, 40)],
        vec![proc(40, 1, "node", "node", Some(1))],
    );
    let scanner = fake.scanner(100, None);
    let killer = Killer::default();
    assert_eq!(
        scanner.stop(target(40, 5999, Some(1)), &killer),
        Err("That port is no longer in use.".to_string())
    );
}

#[test]
fn a_failed_kill_names_the_process_and_keeps_the_first_line() {
    let fake = Fake::new(
        vec![listener(5173, 40)],
        vec![proc(40, 1, "node", "node vite.js", Some(1))],
    );
    let scanner = fake.scanner(100, None);
    let killer = Killer {
        killed: Mutex::new(Vec::new()),
        fail_with: Some("Access is denied.\nmore".into()),
    };
    let error = scanner
        .stop(target(40, 5173, Some(1)), &killer)
        .expect_err("kill fails");
    assert_eq!(error, "Could not stop vite: Access is denied.");
}

#[test]
fn the_system_listener_read_does_not_fail_on_this_machine() {
    assert!(system_listeners().is_ok());
}
