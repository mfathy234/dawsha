//! Finds this app's own utility processes and stops them on quit, never touching the main, renderer or GPU processes (main/childProcesses.ts).

use crate::error::ServiceResult;
use crate::run_launch::kill_run_tree;

/// A process Electron reports for this app, with its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppProcessMetric {
    pub pid: u32,
    pub kind: String,
}

/// The utility processes other than `self_pid`.
pub fn utility_child_pids(metrics: &[AppProcessMetric], self_pid: u32) -> Vec<u32> {
    metrics
        .iter()
        .filter(|metric| metric.kind == "Utility" && metric.pid != self_pid)
        .map(|metric| metric.pid)
        .collect()
}

/// Stops every leftover utility process. Returns each pid with the outcome, so the caller can log failures.
pub fn kill_app_utility_children(
    metrics: &[AppProcessMetric],
    self_pid: u32,
) -> Vec<(u32, ServiceResult<()>)> {
    utility_child_pids(metrics, self_pid)
        .into_iter()
        .map(|pid| (pid, kill_run_tree(pid)))
        .collect()
}
