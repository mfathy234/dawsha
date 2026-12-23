//! The memory of each on-screen session's processes, for its pane footer. Read every ten seconds, off the window's
//! thread.

use super::{App, Msg};
use dawsha_core::ids::SessionId;
use dawsha_services::process_activity::{
    collect_process_activity, read_memory_records, ProcessRoot,
};
use iced::Task;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const READ_EVERY: Duration = Duration::from_secs(10);

/// The running sessions whose pane is on screen, each with the process its terminal started.
fn roots(app: &App) -> Vec<ProcessRoot> {
    app.visible()
        .into_iter()
        .filter_map(|(index, _)| app.panes.get(index))
        .filter(|pane| !pane.ended())
        .filter_map(|pane| {
            let launch = pane.launch.as_ref()?;
            Some(ProcessRoot {
                tab_id: pane.snapshot.session.0.to_string(),
                pid: launch.pid,
                started_at: i64::try_from(launch.started_at).ok()?,
            })
        })
        .collect()
}

pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let due = app
        .live
        .memory_at
        .is_none_or(|at| now.duration_since(at) >= READ_EVERY);
    if !due || app.live.memory_reading {
        return Task::none();
    }
    let roots = roots(app);
    if roots.is_empty() {
        app.live.memory.clear();
        return Task::none();
    }
    app.live.memory_at = Some(now);
    app.live.memory_reading = true;
    crate::work::perform(
        async move {
            let mut totals: HashMap<SessionId, f64> = HashMap::new();
            for process in collect_process_activity(&roots, read_memory_records) {
                if let Ok(session) = process.tab_id.parse() {
                    *totals.entry(SessionId(session)).or_default() += process.memory_bytes;
                }
            }
            totals
        },
        Msg::MemoryRead,
    )
}

pub(super) fn read(app: &mut App, totals: HashMap<SessionId, f64>) {
    app.live.memory_reading = false;
    app.live.memory = totals;
    super::live_info::sync_footers(app);
}
