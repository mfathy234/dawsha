//! Process table parsing, CPU percentages, live readings and Docker stats (processSample.test.ts).

use std::cell::Cell;

use dawsha_services::error::{ServiceError, ServiceResult};
use dawsha_services::process_sample::{
    cpu_percent, cpu_time_ms, parse_docker_stats, parse_live_line, parse_lstart, parse_posix_table,
    parse_windows_table, TableRow,
};
use dawsha_services::process_table::ProcessTable;
use dawsha_services::service_resources::parse_process_lines;

#[test]
fn reads_windows_rows_and_skips_malformed_ones() {
    let json = r#"[{"pid":10,"ppid":4,"name":"node.exe","cmd":"node server.js","started":1000,"mem":2048,"cpu":1500},{"pid":"x","ppid":1},{"pid":0,"ppid":1},null]"#;
    let rows = parse_windows_table(json);
    assert_eq!(
        rows,
        vec![TableRow {
            pid: 10,
            ppid: 4,
            name: "node.exe".into(),
            command: "node server.js".into(),
            started_at: Some(1000),
            memory_bytes: 2048.0,
            cpu_ms: Some(1500.0),
        }]
    );
    assert!(parse_windows_table("not json").is_empty());
    let single = r#"{"pid":5,"ppid":1,"name":"a","cmd":"","started":0,"mem":1,"cpu":2}"#;
    assert_eq!(parse_windows_table(single).len(), 1);
}

#[test]
fn reads_ps_rows_with_start_time_memory_and_cpu_time() {
    let rows = parse_posix_table("  42     1 Mon Jan  2 15:04:05 2006  2048  00:01:30 /usr/bin/node server.js --port 3000\nbad line");
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!((row.pid, row.ppid, row.name.as_str()), (42, 1, "node"));
    assert_eq!(row.memory_bytes, 2048.0 * 1024.0);
    assert_eq!(row.cpu_ms, Some(90_000.0));
    assert_eq!(row.command, "/usr/bin/node server.js --port 3000");
    assert_eq!(row.started_at, parse_lstart("Mon Jan  2 15:04:05 2006"));
    assert!(row.started_at.is_some());
}

#[test]
fn reads_ps_cpu_times() {
    assert_eq!(cpu_time_ms("0:03.50"), Some(3500.0));
    assert_eq!(cpu_time_ms("1-02:00:00"), Some(93_600_000.0));
    assert_eq!(cpu_time_ms("??"), None);
}

#[test]
fn turns_two_totals_into_a_percent_of_one_core_and_is_unknown_otherwise() {
    assert_eq!(
        cpu_percent(Some((1000.0, 0)), Some(1500.0), 2000),
        Some(25.0)
    );
    assert_eq!(cpu_percent(None, Some(5.0), 10), None);
    assert_eq!(cpu_percent(Some((9000.0, 0)), Some(100.0), 2000), None);
    assert_eq!(cpu_percent(Some((0.0, 5)), Some(100.0), 5), None);
    assert_eq!(cpu_percent(Some((0.0, 0)), None, 5), None);
}

#[test]
fn reads_sampler_child_lines_and_ps_rows_for_watched_pids() {
    let line = parse_live_line("123 4096 777").expect("line");
    assert_eq!(
        (line.pid, line.memory_kb, line.cpu_ms),
        (123, 4096.0, 777.0)
    );
    assert!(parse_live_line("--").is_none());
    let rows = parse_process_lines("  42  2048  1.5\n0 33 4\n42 bad 9");
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].pid, rows[0].memory_mb, rows[0].cpu),
        (42, 2.0, Some(1.5))
    );
}

#[test]
fn reads_docker_stats_and_strips_terminal_escapes() {
    let rows = parse_docker_stats("\u{1b}[2J\u{1b}[Hab12cd34ef56\t3.25%\t45.5MiB / 7.6GiB\nnope\nff00ff00ff00\t--\t1.5GiB / 2GiB");
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (rows[0].id.as_str(), rows[0].cpu, rows[0].memory_mb),
        ("ab12cd34ef56", Some(3.25), 46.0)
    );
    assert_eq!(
        (rows[1].id.as_str(), rows[1].cpu, rows[1].memory_mb),
        ("ff00ff00ff00", None, 1536.0)
    );
}

fn row(cpu_ms: f64) -> TableRow {
    TableRow {
        pid: 7,
        ppid: 1,
        name: "n".into(),
        command: "n".into(),
        started_at: Some(100),
        memory_bytes: 1.0,
        cpu_ms: Some(cpu_ms),
    }
}

#[test]
fn shares_one_read_inside_the_time_to_live() {
    let reads = Cell::new(0);
    let clock = Cell::new(0_i64);
    let table = ProcessTable::new(
        || -> ServiceResult<Vec<TableRow>> {
            reads.set(reads.get() + 1);
            Ok(vec![row(0.0)])
        },
        || clock.get(),
        2000,
    );
    table.get(false).expect("first");
    table.get(false).expect("second");
    clock.set(1000);
    table.get(false).expect("third");
    assert_eq!(reads.get(), 1);
    clock.set(3000);
    table.get(false).expect("fourth");
    assert_eq!(reads.get(), 2);
}

#[test]
fn computes_cpu_from_the_previous_reading_and_forgets_it_when_the_process_restarts() {
    let clock = Cell::new(0_i64);
    let next = std::cell::RefCell::new(row(0.0));
    let table = ProcessTable::new(
        || -> ServiceResult<Vec<TableRow>> { Ok(vec![next.borrow().clone()]) },
        || clock.get(),
        0,
    );
    assert_eq!(
        table
            .get(false)
            .expect("first")
            .cpu
            .get(&7)
            .copied()
            .flatten(),
        None
    );
    clock.set(2000);
    *next.borrow_mut() = row(1000.0);
    assert_eq!(
        table
            .get(false)
            .expect("second")
            .cpu
            .get(&7)
            .copied()
            .flatten(),
        Some(50.0)
    );
    clock.set(4000);
    *next.borrow_mut() = TableRow {
        started_at: Some(999),
        ..row(5.0)
    };
    assert_eq!(
        table
            .get(false)
            .expect("third")
            .cpu
            .get(&7)
            .copied()
            .flatten(),
        None
    );
}

#[test]
fn recovers_after_a_failed_read() {
    let fail = Cell::new(true);
    let table = ProcessTable::new(
        || -> ServiceResult<Vec<TableRow>> {
            if fail.get() {
                Err(ServiceError::new("x"))
            } else {
                Ok(Vec::new())
            }
        },
        || 0,
        0,
    );
    assert!(table.get(false).is_err());
    fail.set(false);
    assert!(table.get(false).expect("recovered").rows.is_empty());
}
