//! The profiler service over a stub backend: tools, counters, recordings, traces, exports and heap snapshots.

use dawsha_profiler::model::ProfilerToolName;
use std::fs;
use std::path::PathBuf;

use crate::support::{fixtures, service_over, TempTree};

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
fn close_all_stops_counters_and_recordings() {
    let tree = TempTree::new("closeall");
    let service = service_over(&stub(&tree), &tree.path("data"));
    service.counters_start(18420).expect("counters");
    service.record_start(18420, "Shop.Api").expect("recording");
    service.close_all();
    assert!(!service.counters_read(0).running);
    assert!(service.record_stop().is_err());
}
