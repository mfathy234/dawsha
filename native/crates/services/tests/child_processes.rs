//! Utility child selection: only this app's utility processes, never the renderer, GPU, browser or the app itself (childProcesses.test.ts).

use dawsha_services::child_processes::{utility_child_pids, AppProcessMetric};

fn metric(pid: u32, kind: &str) -> AppProcessMetric {
    AppProcessMetric {
        pid,
        kind: kind.into(),
    }
}

#[test]
fn lists_only_this_app_utility_processes_never_the_renderer_gpu_or_main_process() {
    let metrics = vec![
        metric(100, "Browser"),
        metric(101, "Tab"),
        metric(102, "GPU"),
        metric(103, "Utility"),
        metric(104, "Utility"),
    ];
    assert_eq!(utility_child_pids(&metrics, 100), vec![103, 104]);
}

#[test]
fn never_includes_the_current_process_even_if_it_reports_as_utility() {
    assert!(utility_child_pids(&[metric(7, "Utility")], 7).is_empty());
}

#[test]
fn returns_nothing_when_there_are_no_children() {
    assert!(utility_child_pids(&[], 1).is_empty());
}
