//! The pure readers: the speedscope call tree, counter JSON, gcdump reports and their diff, the payload cap and the tool helpers.

use dawsha_profiler::backend::{dotnet_processes, tool_file};
use dawsha_profiler::counters::{parse_counter_json, CounterKey};
use dawsha_profiler::gcdump::parse_gcdump_report;
use dawsha_profiler::speedscope::{parse_speedscope, FlameData};
use dawsha_profiler::trace_file::parse_trace_file;
use std::fs;

use crate::support::{fixtures, rows, TempTree};

fn read_fixture(name: &str) -> String {
    fs::read_to_string(fixtures().join(name)).unwrap_or_default()
}

fn trace() -> FlameData {
    let value: serde_json::Value =
        serde_json::from_str(&read_fixture("trace.speedscope.json")).unwrap_or_default();
    parse_speedscope(&value)
}

#[test]
fn the_fixture_trace_adds_up_to_its_total_and_sample_count() {
    let flame = trace();
    assert_eq!(flame.total_ms, 130.0);
    assert_eq!(flame.samples, 11);
    assert_eq!(flame.threads, 2);
    assert_eq!(flame.names[0], "All threads");
}

#[test]
fn a_trace_file_on_disk_is_read_and_a_broken_one_is_refused() {
    let tree = TempTree::new("tracefile");
    tree.write("trace.json", &read_fixture("trace.speedscope.json"));
    let flame = parse_trace_file(&tree.path("trace.json")).expect("read");
    assert_eq!(flame.total_ms, 130.0);
    assert!(parse_trace_file(&tree.path("missing.json")).is_err());
    tree.write("broken.json", "not json");
    assert!(parse_trace_file(&tree.path("broken.json")).is_err());
}

#[test]
fn counter_json_reads_complete_events_and_leaves_a_partial_one() {
    let text = "{ \"TargetProcess\": \"x\", \"Events\": [{ \"timestamp\": \"2026-12-15T10:00:10.123\", \"provider\": \"System.Runtime\", \"name\": \"Working Set (MB)\", \"tags\": \"\", \"value\": 180 }, { \"timestamp\": \"2026-12-15T10:00:10.123\", \"name\": \"CPU Usage (%)\", \"tags\": \"\", \"value\": 20 }, {\"timestamp\": \"2026-12-15T10:00:11";
    let (rows, consumed) = parse_counter_json(text);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].key, CounterKey::Memory);
    assert!(consumed > 0);
    assert!(consumed < text.len());
    assert_eq!(parse_counter_json("nothing").1, 0);
}

#[test]
fn a_gcdump_report_gives_totals_and_the_type_table() {
    let report = parse_gcdump_report(&read_fixture("gcdump-1.txt"));
    assert_eq!(report.total_bytes, 117_850_000);
    assert_eq!(report.total_objects, 70_000);
    assert_eq!(report.types.len(), 4);
    assert_eq!(report.types[0].name, "System.String");
    assert_eq!(report.types[0].count, 48_210);
    assert!(parse_gcdump_report("").types.is_empty());
}

#[test]
fn the_process_list_keeps_dotnet_work_and_drops_ours() {
    let found = dotnet_processes(&rows(), 500);
    let pids: Vec<u32> = found.iter().map(|process| process.pid).collect();
    assert_eq!(pids, vec![18420, 20311]);
    assert_eq!(found[0].name, "Shop.Api");
    assert_eq!(found[0].run.as_deref(), Some("Shop.Api"));
    assert_eq!(found[0].port, Some(5000));
}

#[test]
fn a_tool_is_found_in_the_override_folder_then_the_user_tools_folder() {
    let tree = TempTree::new("toolfile");
    let name = if cfg!(windows) {
        "dotnet-gcdump.exe"
    } else {
        "dotnet-gcdump"
    };
    assert_eq!(tool_file("dotnet-gcdump", None, None), "dotnet-gcdump");
    tree.write(&format!("home/.dotnet/tools/{name}"), "x");
    let home = tree.path("home");
    assert_eq!(
        tool_file("dotnet-gcdump", None, Some(&home)),
        home.join(".dotnet")
            .join("tools")
            .join(name)
            .to_string_lossy()
    );
    tree.write(&format!("override/{name}"), "x");
    let over = tree.path("override");
    assert_eq!(
        tool_file("dotnet-gcdump", Some(&over), Some(&home)),
        over.join(name).to_string_lossy()
    );
}
