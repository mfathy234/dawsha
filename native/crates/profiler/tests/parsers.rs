//! The pure readers: the speedscope call tree, counter JSON, gcdump reports and their diff, the payload cap and the tool helpers.

use dawsha_profiler::backend::{
    dotnet_processes, install_args, is_dotnet_command, tool_file, PROFILER_TOOL_VERSION,
};
use dawsha_profiler::counters::{
    counter_key, fold_samples, parse_counter_json, CounterKey, CounterRow,
};
use dawsha_profiler::gcdump::{diff_heaps, parse_gcdump_report};
use dawsha_profiler::model::ProfilerToolName;
use dawsha_profiler::speedscope::{classify_frame, parse_speedscope, FlameData};
use dawsha_profiler::trace_file::{cap_payload, parse_trace_file};
use std::fs;

mod support;
use support::{fixtures, rows, TempTree};

fn read_fixture(name: &str) -> String {
    fs::read_to_string(fixtures().join(name)).unwrap_or_default()
}

fn trace() -> FlameData {
    let value: serde_json::Value =
        serde_json::from_str(&read_fixture("trace.speedscope.json")).unwrap_or_default();
    parse_speedscope(&value)
}

fn row(time: &str, key: CounterKey, value: f64) -> CounterRow {
    CounterRow {
        time: time.to_owned(),
        key,
        value,
    }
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
fn hot_spots_put_the_biggest_self_time_first_with_their_kind() {
    let flame = trace();
    let first = flame.hot.first().expect("a hot spot");
    assert_eq!(first.name, "Shop.Orders.OrderService.Load(Guid)");
    assert_eq!(first.self_ms, 40.0);
    assert_eq!(first.total_ms, 80.0);
    assert_eq!(first.kind, 0);
    let kinds: Vec<(String, u8)> = flame
        .hot
        .iter()
        .map(|spot| (spot.name.clone(), spot.kind))
        .collect();
    assert!(kinds.contains(&("Npgsql.NpgsqlCommand.ExecuteReader()".to_owned(), 2)));
    assert!(kinds.contains(&("System.Text.Json.JsonSerializer.Serialize()".to_owned(), 1)));
    assert!(kinds.contains(&("libcoreclr!JIT_New".to_owned(), 3)));
}

#[test]
fn frames_are_classified_by_their_names() {
    assert_eq!(
        classify_frame("Shop.Api.Controllers.OrdersController.Get(Guid)"),
        0
    );
    assert_eq!(
        classify_frame("System.Text.Json.JsonSerializer.Serialize()"),
        1
    );
    assert_eq!(classify_frame("System.IO.File.ReadAllText()"), 2);
    assert_eq!(classify_frame("libcoreclr!JIT_New"), 3);
    assert_eq!(classify_frame(""), 0);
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
fn a_tree_over_the_limit_is_folded_and_one_under_it_is_kept() {
    let flame = trace();
    assert_eq!(cap_payload(flame.clone(), usize::MAX), flame);
    let capped = cap_payload(flame.clone(), 1);
    assert!(capped.rows.len() <= flame.rows.len());
    assert!(capped.truncated);
}

#[test]
fn counter_names_map_to_charts_in_both_styles() {
    assert_eq!(counter_key("CPU Usage (%)"), Some(CounterKey::Cpu));
    assert_eq!(counter_key("Working Set (MB)"), Some(CounterKey::Memory));
    assert_eq!(
        counter_key("Gen 0 GC Count (Count / 1 sec)"),
        Some(CounterKey::Gc0)
    );
    assert_eq!(
        counter_key("Gen 2 GC Count (Count / 1 sec)"),
        Some(CounterKey::Gc2)
    );
    assert_eq!(
        counter_key("Allocation Rate (B / 1 sec)"),
        Some(CounterKey::Alloc)
    );
    assert_eq!(counter_key("Exception Count"), None);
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
fn counter_rows_fold_into_one_sample_per_time_with_cpu_as_a_percent() {
    let csv = read_fixture("counters.csv");
    assert!(csv.starts_with("Timestamp,"));
    let rows = vec![
        row("t1", CounterKey::CpuTime, 2.0),
        row("t1", CounterKey::CpuCount, 4.0),
        row("t1", CounterKey::Alloc, 2_097_152.0),
        row("t2", CounterKey::Gc1, 3.0),
    ];
    let samples = fold_samples(&rows, 7);
    assert_eq!(samples.len(), 2);
    assert_eq!(samples[0].seq, 7);
    assert_eq!(samples[0].cpu, Some(50.0));
    assert_eq!(samples[0].alloc, Some(2.0));
    assert_eq!(samples[1].gc1, Some(3.0));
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
fn two_snapshots_diff_by_type_with_the_biggest_change_first() {
    let before = parse_gcdump_report(&read_fixture("gcdump-1.txt"));
    let after = parse_gcdump_report(&read_fixture("gcdump-2.txt"));
    let diff = diff_heaps(&before, &after);
    assert_eq!(diff.bytes_delta, 137_150_000 - 117_850_000);
    assert_eq!(diff.objects_added, 13_680 + 12_480 + 2_570 + 1_000);
    assert_eq!(diff.rows[0].name, "System.String");
    assert_eq!(diff.rows[0].bytes_delta, 1_040_000);
}

#[test]
fn the_tool_pin_names_an_exact_version_for_every_tool() {
    for tool in [
        ProfilerToolName::DotnetTrace,
        ProfilerToolName::DotnetCounters,
        ProfilerToolName::DotnetGcdump,
    ] {
        let expected: Vec<String> = [
            "tool",
            "install",
            "-g",
            tool.as_str(),
            "--version",
            PROFILER_TOOL_VERSION,
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(install_args(tool), expected);
    }
    assert_eq!(PROFILER_TOOL_VERSION.split('.').count(), 3);
}

#[test]
fn dotnet_commands_are_recognised_by_their_line_and_built_apps() {
    assert!(is_dotnet_command("dotnet Shop.Api.dll"));
    assert!(is_dotnet_command(
        "\"C:\\Program Files\\dotnet\\dotnet.exe\" run"
    ));
    assert!(is_dotnet_command(
        "C:\\work\\Shop\\bin\\Debug\\net9.0\\Shop.exe"
    ));
    assert!(!is_dotnet_command("chrome --type=renderer"));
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
