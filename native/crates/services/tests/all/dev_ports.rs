//! Dev ports: listener merging, host classes, noise, ownership through the parent chain, run and TLS detection, stop rules and wording (shared/devPorts.ts and tests/unit/devPorts.test.ts).

use dawsha_services::dev_ports::{
    build_dev_ports, can_offer_stop, descendants_of, merge_listeners, port_in_use, stoppable,
    BuildInput, DevPort, ListenHost, Listener, PortNoise, PtyRoot,
};
use dawsha_services::process_sample::TableRow;
use dawsha_services::run_processes::PortRoot;

fn proc(pid: u32, ppid: u32, name: &str, command: &str, started_at: Option<i64>) -> TableRow {
    TableRow {
        pid,
        ppid,
        name: name.to_string(),
        command: command.to_string(),
        started_at,
        memory_bytes: 0.0,
        cpu_ms: None,
    }
}

fn listener(port: u16, pid: u32, host: ListenHost) -> Listener {
    Listener { port, pid, host }
}

fn tab(id: &str, pid: u32) -> PtyRoot {
    PtyRoot {
        tab_id: id.to_string(),
        pid,
    }
}

fn build(
    listeners: &[Listener],
    processes: &[TableRow],
    roots: &[PtyRoot],
    runs: &[PortRoot],
    self_pid: u32,
) -> Vec<DevPort> {
    build_dev_ports(&BuildInput {
        listeners,
        processes,
        roots,
        runs,
        self_pid,
    })
}

#[test]
fn merging_joins_ipv4_and_ipv6_rows_of_one_server() {
    let rows = [
        listener(5173, 18420, ListenHost::Any),
        listener(5173, 18420, ListenHost::Loopback),
        listener(80, 1, ListenHost::Loopback),
        listener(80, 2, ListenHost::Loopback),
    ];
    let merged = merge_listeners(&rows);
    assert_eq!(merged.len(), 3);
    assert_eq!(merged[0], listener(80, 1, ListenHost::Loopback));
    assert_eq!(merged[1], listener(80, 2, ListenHost::Loopback));
    assert_eq!(merged[2], listener(5173, 18420, ListenHost::Any));
}

#[test]
fn ownership_follows_the_parent_chain_to_a_tab() {
    let table = [
        proc(10, 1, "Dawsha.exe", "Dawsha", Some(1000)),
        proc(20, 10, "cmd.exe", "cmd", Some(1001)),
        proc(30, 20, "npm.cmd", "npm", Some(1002)),
        proc(40, 30, "node.exe", "node vite.js", Some(1003)),
        proc(50, 10, "cmd.exe", "cmd", Some(1004)),
        proc(60, 1, "node.exe", "node", Some(1005)),
        proc(70, 10, "cloudflared.exe", "cloudflared", Some(1006)),
        proc(80, 1, "svchost.exe", "svchost", Some(1007)),
    ];
    let listeners = [
        listener(5173, 40, ListenHost::Loopback),
        listener(3000, 60, ListenHost::Loopback),
        listener(7001, 70, ListenHost::Loopback),
        listener(8000, 80, ListenHost::Any),
        listener(9100, 999, ListenHost::Any),
    ];
    let roots = [tab("tab-a", 20), tab("tab-b", 50)];
    let ports = build(&listeners, &table, &roots, &[], 10);
    let by = |port: u16| {
        ports
            .iter()
            .find(|item| item.port == port)
            .expect("port present")
    };
    assert_eq!(by(5173).tab_id.as_deref(), Some("tab-a"));
    assert_eq!(by(5173).name, "vite");
    assert_eq!(by(5173).noise, None);
    assert_eq!(by(3000).tab_id, None);
    assert_eq!(by(3000).noise, None);
    assert_eq!(by(7001).noise, Some(PortNoise::Dawsha));
    assert_eq!(by(8000).noise, Some(PortNoise::System));
    assert_eq!(by(9100).name, "Unknown");
    assert_eq!(by(9100).tab_id, None);
}

#[test]
fn a_reused_parent_pid_is_not_trusted() {
    let table = [
        proc(20, 10, "cmd.exe", "cmd", Some(5000)),
        proc(40, 20, "node.exe", "node", Some(1000)),
    ];
    let ports = build(
        &[listener(5173, 40, ListenHost::Loopback)],
        &table,
        &[tab("tab-a", 20)],
        &[],
        1,
    );
    assert_eq!(ports[0].tab_id, None);
}

#[test]
fn a_cycle_in_the_table_terminates() {
    let table = [proc(1, 2, "a", "a", Some(1)), proc(2, 1, "b", "b", Some(2))];
    let ports = build(&[listener(4000, 1, ListenHost::Any)], &table, &[], &[], 99);
    assert_eq!(ports[0].tab_id, None);
}

#[test]
fn descendants_come_children_first_and_skip_reused_pids() {
    let table = [
        proc(20, 10, "cmd", "cmd", Some(1000)),
        proc(30, 20, "npm", "npm", Some(1001)),
        proc(40, 30, "node", "node", Some(1002)),
        proc(45, 20, "late", "late", Some(1010)),
    ];
    assert_eq!(descendants_of(20, &table), vec![40, 30, 45]);
    let rows = [
        proc(20, 1, "cmd", "cmd", Some(5000)),
        proc(30, 20, "npm", "npm", Some(6000)),
        proc(31, 20, "old", "old", Some(100)),
    ];
    assert_eq!(descendants_of(20, &rows), vec![30]);
}

#[test]
fn port_in_use_reads_common_messages() {
    assert_eq!(
        port_in_use("Error: listen EADDRINUSE: address already in use :::5173"),
        Some(5173)
    );
    assert_eq!(port_in_use("Error: listen EADDRINUSE: address already in use 127.0.0.1:8080\n  at Server.setupListenHandle"), Some(8080));
    assert_eq!(port_in_use("Port 3000 is already in use"), Some(3000));
    assert_eq!(
        port_in_use("\u{1b}[31mError\u{1b}[0m: Port 4321 is in use, trying another one"),
        Some(4321)
    );
    assert_eq!(
        port_in_use("Failed to bind to http://localhost:5000: address already in use"),
        Some(5000)
    );
    assert_eq!(port_in_use("all good on port 5173"), None);
}

#[test]
fn stop_rules_refuse_dawsha_its_ancestors_and_system_pids() {
    let base = DevPort {
        run: None,
        https: false,
        port: 5173,
        pid: 40,
        name: "vite".into(),
        command: String::new(),
        started_at: None,
        host: ListenHost::Any,
        tab_id: None,
        noise: None,
    };
    assert!(stoppable(&base, 10, &[10, 9, 8]));
    assert!(!stoppable(
        &DevPort {
            pid: 10,
            ..base.clone()
        },
        10,
        &[9]
    ));
    assert!(!stoppable(
        &DevPort {
            pid: 9,
            ..base.clone()
        },
        10,
        &[9, 8]
    ));
    assert!(!stoppable(
        &DevPort {
            pid: 4,
            ..base.clone()
        },
        10,
        &[9]
    ));
    assert!(!stoppable(
        &DevPort {
            noise: Some(PortNoise::Dawsha),
            ..base.clone()
        },
        10,
        &[9]
    ));
    assert!(!stoppable(
        &DevPort {
            noise: Some(PortNoise::System),
            ..base.clone()
        },
        10,
        &[9]
    ));
    assert!(!can_offer_stop(Some(PortNoise::System), 40));
    assert!(can_offer_stop(Some(PortNoise::OtherHost), 40));
    assert!(can_offer_stop(None, 40));
}
