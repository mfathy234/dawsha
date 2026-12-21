//! The profiler service over a stub backend: tools, counters, recordings, traces, exports and heap snapshots.

use dawsha_profiler::model::ProfilerToolName;
use dawsha_profiler::service::ExportKind;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

mod support;
use support::{fixtures, service_over, TempTree};

fn stub(tree: &TempTree) -> PathBuf {
    tree.copy_fixtures(&fixtures(), "stub");
    tree.path("stub")
}

#[test]
fn status_reports_missing_tools_and_install_adds_one_by_name() {
    let tree = TempTree::new("status");
    let stub = stub(&tree);
    fs::write(stub.join("missing.txt"), "dotnet-trace\ndotnet-counters").expect("missing");
    let service = service_over(&stub, &tree.path("data"));
    let before = service.status();
    assert_eq!(
        before.tools,
        vec![
            (ProfilerToolName::DotnetTrace, false),
            (ProfilerToolName::DotnetCounters, false),
            (ProfilerToolName::DotnetGcdump, true)
        ]
    );
    assert!(service.install(ProfilerToolName::DotnetTrace).is_ok());
    assert!(service
        .status()
        .tools
        .contains(&(ProfilerToolName::DotnetTrace, true)));
    assert_eq!(
        fs::read_to_string(stub.join("installs.log")).unwrap_or_default(),
        "dotnet tool install -g dotnet-trace\n"
    );
    assert!(ProfilerToolName::from_name("rm -rf").is_none());
}

#[test]
fn counters_are_tailed_and_only_samples_after_the_last_seen_are_returned() {
    let tree = TempTree::new("counters");
    let service = service_over(&stub(&tree), &tree.path("data"));
    service.counters_start(18420).expect("counters started");
    std::thread::sleep(Duration::from_millis(700));
    let first = service.counters_read(0);
    assert!(first.running);
    assert!(!first.samples.is_empty());
    let last = first.samples.last().map_or(0, |sample| sample.seq);
    std::thread::sleep(Duration::from_millis(600));
    let next = service.counters_read(last);
    assert!(next.samples.iter().all(|sample| sample.seq > last));
    service.counters_stop();
    let stopped = service.counters_read(0);
    assert!(!stopped.running);
    assert!(stopped.samples.is_empty());
}

#[test]
fn counters_refuse_a_process_that_is_not_one() {
    let tree = TempTree::new("badpid");
    let service = service_over(&stub(&tree), &tree.path("data"));
    assert!(service.counters_start(3).is_err());
}

#[test]
fn a_recording_stops_into_an_open_trace_and_is_listed() {
    let tree = TempTree::new("record");
    let service = service_over(&stub(&tree), &tree.path("data"));
    service.record_start(18420, "Shop.Api").expect("started");
    assert!(service.record_start(18420, "Shop.Api").is_err());
    let stopped = service.record_stop().expect("stopped");
    assert_eq!(stopped.flame.total_ms, 130.0);
    assert_eq!(stopped.trace.label, "Shop.Api");
    let listed: Vec<String> = service.traces().into_iter().map(|trace| trace.id).collect();
    assert_eq!(listed, vec![stopped.trace.id.clone()]);
    assert!(service.open_trace("../escape").is_err());
    assert!(service.record_stop().is_err());
}

#[test]
fn a_trace_keeps_its_duration_and_samples_and_exports_its_file_or_hot_spots() {
    let tree = TempTree::new("export");
    let service = service_over(&stub(&tree), &tree.path("data"));
    service.record_start(18420, "Shop.Api").expect("started");
    let stopped = service.record_stop().expect("stopped");
    let listed = service.traces();
    assert_eq!(listed[0].duration_ms, Some(130.0));
    assert_eq!(listed[0].samples, Some(11));
    let target = tree.path("out.json");
    service
        .export_to(&stopped.trace.id, ExportKind::Trace, &target)
        .expect("trace exported");
    let exported: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&target).unwrap_or_default()).unwrap_or_default();
    assert_eq!(
        exported
            .get("profiles")
            .and_then(|value| value.as_array())
            .map(Vec::len),
        Some(2)
    );
    let csv = tree.path("hot.csv");
    service
        .export_to(&stopped.trace.id, ExportKind::Hot, &csv)
        .expect("hot spots exported");
    let text = fs::read_to_string(&csv).unwrap_or_default();
    let lines: Vec<&str> = text.trim().lines().collect();
    assert_eq!(lines[0], "Method,Self ms,Total ms,Kind");
    assert_eq!(
        lines[1],
        "\"Shop.Orders.OrderService.Load(Guid)\",40,80,App code"
    );
    assert!(service
        .export_to("../x", ExportKind::Trace, &tree.path("x.json"))
        .is_err());
    assert!(!tree.path("x.json").exists());
}

#[test]
fn heap_snapshots_are_taken_diffed_and_survive_a_restart() {
    let tree = TempTree::new("heap");
    let stub = stub(&tree);
    let service = service_over(&stub, &tree.path("data"));
    let first = service
        .heap_take(18420, "Shop.Api")
        .expect("first snapshot");
    let second = service
        .heap_take(18420, "Shop.Api")
        .expect("second snapshot");
    let diff = service.heap_diff(&first.id, &second.id).expect("diff");
    assert_eq!(diff.rows[0].name, "System.String");
    let again = service_over(&stub, &tree.path("data"));
    let listed: Vec<String> = again.heap_list().into_iter().map(|heap| heap.id).collect();
    assert_eq!(listed, vec![first.id.clone(), second.id.clone()]);
    assert!(again.heap_diff(&first.id, &second.id).is_ok());
}

#[test]
fn a_missing_snapshot_is_reported_when_diffing() {
    let tree = TempTree::new("missingheap");
    let service = service_over(&stub(&tree), &tree.path("data"));
    assert!(service.heap_diff("heap-1-2-a", "heap-3-4-b").is_err());
}

#[test]
fn close_all_stops_counters_and_recordings() {
    let tree = TempTree::new("closeall");
    let service = service_over(&stub(&tree), &tree.path("data"));
    service.counters_start(18420).expect("counters");
    service.record_start(18420, "Shop.Api").expect("recording");
    service.close_all();
    assert!(!service.counters_read(0).running);
    assert!(service.record_stop().is_err());
}
