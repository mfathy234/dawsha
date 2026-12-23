//! Process table parsing, CPU percentages, live readings and Docker stats (processSample.test.ts).

use dawsha_services::process_sample::{parse_docker_stats, parse_windows_table, TableRow};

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
