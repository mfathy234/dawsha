//! Tracks Claude pane sessions and reads their operations snapshots off the window thread.

use std::time::Instant;

use iced::Task;

use crate::app::{App, Msg};
use crate::ops_feed::{list_ops, ops_dirs, OpsSnapshot, POLL_EVERY};

/// Replaces the tracked session set only when a pane match changes it.
pub(super) fn track(app: &mut App, mut tracked: Vec<String>) -> Task<Msg> {
    tracked.sort();
    tracked.dedup();
    if app.ops.tracked == tracked {
        return Task::none();
    }
    app.ops.tracked = tracked;
    app.ops.generation = app.ops.generation.saturating_add(1);
    app.ops.snapshots.clear();
    app.ops.error = None;
    app.ops.busy = false;
    app.ops.next = None;
    Task::none()
}

/// Starts the one second snapshot read when sessions are tracked and the poll is due.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.ops.tracked.is_empty() || app.ops.busy || app.ops.next.is_some_and(|next| next > now) {
        return Task::none();
    }
    let tracked = app.ops.tracked.clone();
    let generation = app.ops.generation;
    app.ops.busy = true;
    app.ops.next = Some(now + POLL_EVERY);
    crate::work::perform(
        async move { list_ops(&ops_dirs(), &tracked) },
        move |result| Msg::OpsRead { generation, result },
    )
}

/// Applies the latest read only if no newer session set has replaced it.
pub(super) fn loaded(
    app: &mut App,
    generation: u64,
    result: Result<Vec<OpsSnapshot>, String>,
) -> Task<Msg> {
    if generation != app.ops.generation {
        return Task::none();
    }
    app.ops.busy = false;
    match result {
        Ok(snapshots) => {
            app.ops.snapshots = snapshots;
            app.ops.error = None;
        }
        Err(error) => app.ops.error = Some(error),
    }
    Task::none()
}
