//! Dev ports: listener merging, host classes, noise, ownership through the parent chain, run and TLS detection, stop rules and wording (shared/devPorts.ts and tests/unit/devPorts.test.ts).

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use dawsha_services::dev_ports::{
    build_dev_ports, can_offer_stop, conflicts_of, descendants_of, display_name, format_uptime,
    host_of, lineage_of, merge_listeners, note_wish, owner_tab, port_in_use, port_url,
    stop_confirmation, stoppable, system_noise, under_pid, visible_ports, BuildInput, DevPort,
    ListenHost, Listener, PortNoise, PortWish, PtyRoot, CONFLICT_WINDOW_MS,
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

fn run_root(pid: u32, id: &str, framework: Option<&str>, output: &str) -> PortRoot {
    PortRoot {
        pid,
        id: id.to_string(),
        project_id: "p".to_string(),
        name: "Client".to_string(),
        output: output.to_string(),
        framework: framework.map(str::to_string),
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
fn a_mixed_loopback_and_other_pair_is_other_unless_any() {
    let merged = merge_listeners(&[
        listener(9000, 5, ListenHost::Loopback),
        listener(9000, 5, ListenHost::Other),
    ]);
    assert_eq!(merged[0].host, ListenHost::Other);
}

#[test]
fn host_classes_follow_the_bind_address() {
    let v4 = |a, b, c, d| IpAddr::V4(Ipv4Addr::new(a, b, c, d));
    assert_eq!(host_of(v4(0, 0, 0, 0)), ListenHost::Any);
    assert_eq!(host_of(IpAddr::V6(Ipv6Addr::UNSPECIFIED)), ListenHost::Any);
    assert_eq!(host_of(v4(127, 0, 0, 1)), ListenHost::Loopback);
    assert_eq!(host_of(v4(127, 9, 9, 9)), ListenHost::Loopback);
    assert_eq!(
        host_of(IpAddr::V6(Ipv6Addr::LOCALHOST)),
        ListenHost::Loopback
    );
    assert_eq!(
        host_of(IpAddr::V6(Ipv6Addr::new(0, 0, 0, 0, 0, 0xffff, 0x7f00, 1))),
        ListenHost::Loopback
    );
    assert_eq!(host_of(v4(192, 168, 1, 5)), ListenHost::Other);
    assert_eq!(
        host_of(IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1))),
        ListenHost::Other
    );
}

#[test]
fn noise_hides_well_known_high_and_non_local_ports() {
    assert_eq!(
        system_noise(80, "nginx", ListenHost::Any),
        Some(PortNoise::System)
    );
    assert_eq!(
        system_noise(5040, "svchost", ListenHost::Any),
        Some(PortNoise::System)
    );
    assert_eq!(
        system_noise(50000, "node", ListenHost::Any),
        Some(PortNoise::System)
    );
    assert_eq!(
        system_noise(5173, "node", ListenHost::Other),
        Some(PortNoise::OtherHost)
    );
    assert_eq!(system_noise(5173, "node", ListenHost::Loopback), None);
    assert_eq!(system_noise(5432, "postgres", ListenHost::Any), None);
    assert_eq!(
        system_noise(5173, "SvcHost.EXE", ListenHost::Loopback),
        Some(PortNoise::System)
    );
}

#[test]
fn display_name_names_the_tool_behind_a_runtime() {
    let vite = proc(
        1,
        0,
        "node.exe",
        r#""C:\Program Files\nodejs\node.exe" C:\app\node_modules\vite\bin\vite.js --port 5173"#,
        None,
    );
    assert_eq!(display_name(Some(&vite)), "vite");
    assert_eq!(
        display_name(Some(&proc(
            1,
            0,
            "node",
            "node /app/node_modules/.bin/next dev",
            None
        ))),
        "next"
    );
    assert_eq!(
        display_name(Some(&proc(1, 0, "node.exe", "node server.js", None))),
        "node"
    );
    assert_eq!(
        display_name(Some(&proc(1, 0, "java.exe", "java -jar gateway.jar", None))),
        "java"
    );
    assert_eq!(
        display_name(Some(&proc(1, 0, "Client.exe", "Client.exe", None))),
        "Client"
    );
    assert_eq!(display_name(None), "Unknown");
}

#[test]
fn keeps_managed_angular_and_blazor_servers_visible() {
    let processes = [
        proc(1, 0, "Dawsha", "Dawsha", Some(1001)),
        proc(2, 1, "npm", "npm", Some(1002)),
        proc(3, 2, "node", "node ng.js serve", Some(1003)),
        proc(4, 1, "dotnet", "dotnet", Some(1004)),
        proc(5, 4, "Client.exe", "Client.exe", Some(1005)),
        proc(6, 1, "helper", "helper", Some(1006)),
    ];
    let listeners = [
        listener(4201, 3, ListenHost::Loopback),
        listener(5111, 5, ListenHost::Loopback),
        listener(7123, 5, ListenHost::Loopback),
        listener(9999, 6, ListenHost::Loopback),
    ];
    let runs = [
        run_root(2, "a", None, "Local: https://localhost:4201/"),
        run_root(
            4,
            "b",
            Some("Blazor"),
            "Now listening on: http://localhost:5111\nNow listening on: https://localhost:7123",
        ),
    ];
    let ports = build(&listeners, &processes, &[], &runs, 1);
    let shown: Vec<String> = visible_ports(&ports, false)
        .iter()
        .map(|port| port.name.clone())
        .collect();
    assert_eq!(shown, vec!["Angular", "Blazor", "Blazor"]);
    let urls: Vec<String> = ports.iter().take(3).map(port_url).collect();
    assert_eq!(
        urls,
        vec![
            "https://localhost:4201",
            "http://localhost:5111",
            "https://localhost:7123"
        ]
    );
    assert_eq!(ports[2].run.as_ref().map(|run| run.id.as_str()), Some("b"));
}

#[test]
fn an_ipv6_loopback_https_listener_is_tls() {
    let processes = [proc(
        91,
        0,
        "dotnet",
        "dotnet run --urls https://[::1]:7443",
        Some(1),
    )];
    let ports = build(
        &[listener(7443, 91, ListenHost::Loopback)],
        &processes,
        &[],
        &[],
        1,
    );
    assert_eq!(port_url(&ports[0]), "https://localhost:7443");
}

#[test]
fn angular_ssl_flag_turns_tls_on_unless_disabled() {
    let on = proc(3, 0, "node", "node ng.js serve --ssl", Some(1));
    let off = proc(4, 0, "node", "node ng.js serve --ssl false", Some(1));
    let ports = build(
        &[
            listener(4200, 3, ListenHost::Loopback),
            listener(4300, 4, ListenHost::Loopback),
        ],
        &[on, off],
        &[],
        &[],
        1,
    );
    assert!(ports[0].https);
    assert!(!ports[1].https);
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
fn lineage_and_under_pid_walk_upward() {
    let table = [
        proc(10, 1, "a", "a", None),
        proc(20, 10, "b", "b", None),
        proc(30, 20, "c", "c", None),
    ];
    let by_pid: HashMap<u32, &TableRow> = table.iter().map(|row| (row.pid, row)).collect();
    assert_eq!(lineage_of(30, &by_pid), vec![30, 20, 10]);
    assert!(under_pid(30, 10, &by_pid));
    assert!(!under_pid(10, 30, &by_pid));
    assert_eq!(
        owner_tab(30, &by_pid, &[tab("x", 10)]),
        Some("x".to_string())
    );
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
fn port_in_use_ignores_clock_times() {
    assert_eq!(
        port_in_use("[10:42:17] Error: listen EADDRINUSE: address already in use :::5173"),
        Some(5173)
    );
    assert_eq!(
        port_in_use("10:42:17.123 address already in use 127.0.0.1:8080"),
        Some(8080)
    );
    assert_eq!(
        port_in_use("12:00:01 Failed to bind to http://localhost:5000: address already in use"),
        Some(5000)
    );
    assert_eq!(port_in_use("12:00:01 EADDRINUSE"), None);
}

#[test]
fn port_in_use_handles_non_ascii_and_empty_text() {
    assert_eq!(port_in_use(""), None);
    assert_eq!(
        port_in_use("منفذ 5173 مستخدم: Port 5173 is already in use"),
        Some(5173)
    );
}

#[test]
fn wishes_keep_one_entry_per_tab_and_port_newest_first() {
    let wishes = note_wish(&[], "a", "Port 5173 is already in use", 1000);
    let wishes = note_wish(&wishes, "b", "Port 3000 is already in use", 1100);
    let wishes = note_wish(&wishes, "a", "Port 5173 is already in use", 1200);
    assert_eq!(wishes.len(), 2);
    assert_eq!(
        wishes[0],
        PortWish {
            tab_id: "a".into(),
            port: 5173,
            at: 1200
        }
    );
    assert_eq!(wishes[1].tab_id, "b");
    let ignored = note_wish(&wishes, "c", &"x".repeat(9000), 1300);
    assert_eq!(ignored.len(), 2);
}

#[test]
fn conflicts_report_a_tab_that_wanted_a_port_another_holds() {
    let ports = build(
        &[listener(5173, 40, ListenHost::Any)],
        &[
            proc(20, 1, "cmd", "cmd", None),
            proc(40, 20, "node", "node", None),
        ],
        &[tab("a", 20), tab("b", 99)],
        &[],
        1,
    );
    let wish = |tab: &str, port, at| PortWish {
        tab_id: tab.into(),
        port,
        at,
    };
    let found = conflicts_of(&[wish("b", 5173, 1000)], &ports, 2000);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].port, found[0].tab_id.as_str(), found[0].holder_pid),
        (5173, "b", 40)
    );
    assert!(conflicts_of(&[wish("b", 5173, 0)], &ports, CONFLICT_WINDOW_MS + 1).is_empty());
    assert!(conflicts_of(&[wish("a", 5173, 1000)], &ports, 2000).is_empty());
    assert!(conflicts_of(&[wish("b", 6000, 1000)], &ports, 2000).is_empty());
}

#[test]
fn uptime_shows_the_two_largest_units() {
    assert_eq!(format_uptime(45_000), "45s");
    assert_eq!(format_uptime(5 * 60_000), "5m");
    assert_eq!(format_uptime(72 * 60_000), "1h 12m");
    assert_eq!(format_uptime((3 * 24 + 4) * 3_600_000), "3d 4h");
    assert_eq!(format_uptime(-5), "0s");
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

#[test]
fn stop_wording_names_the_process_and_the_owner() {
    let port = DevPort {
        run: None,
        https: false,
        port: 5173,
        pid: 40,
        name: "vite".into(),
        command: String::new(),
        started_at: None,
        host: ListenHost::Any,
        tab_id: Some("a".into()),
        noise: None,
    };
    let owned = stop_confirmation(&port, Some("the Claude session"));
    assert_eq!(owned.title, "Stop vite on port 5173?");
    assert_eq!(owned.body, "This ends vite (PID 40), started by the Claude session, and anything it started. Anything it has not saved is lost.");
    assert_eq!(owned.confirm_label, "Stop vite on :5173");
    let outside = stop_confirmation(&port, None);
    assert_eq!(outside.body, "Dawsha did not start this process. Stopping it ends vite (PID 40) and anything it started, for everything that uses port 5173.");
}
