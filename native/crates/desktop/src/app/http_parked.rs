//! What belongs to a project that is not on the screen: a run still going there and an error that arrived late.

use super::HttpState;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

struct Run {
    owner: Option<String>,
    id: String,
    cancel: Option<Arc<AtomicBool>>,
    progress: Option<dawsha_http::RunProgress>,
    collection: Option<String>,
    folder: Option<String>,
    order: Vec<String>,
    skipped: Vec<String>,
}

#[derive(Default)]
pub struct Parked {
    runs: Vec<Run>,
    errors: HashMap<Option<String>, String>,
}

impl Parked {
    /// Keeps an error of the project it came from until that one is shown again.
    pub(super) fn keep_error(&mut self, owner: Option<String>, error: String) {
        self.errors.insert(owner, error);
    }

    pub(super) fn take_error(&mut self, owner: &Option<String>) -> Option<String> {
        self.errors.remove(owner)
    }

    pub(super) fn progress(&mut self, id: &str, progress: dawsha_http::RunProgress) {
        if let Some(run) = self.runs.iter_mut().find(|run| run.id == id) {
            run.progress = Some(progress);
        }
    }

    /// Drops a finished run and says whose it was.
    pub(super) fn finished(&mut self, id: &str) -> Option<Option<String>> {
        let at = self.runs.iter().position(|run| run.id == id)?;
        Some(self.runs.remove(at).owner)
    }
}

/// Sets the running run aside before the state of its project is dropped.
pub(super) fn park(state: &mut HttpState) {
    if !state.running {
        return;
    }
    let Some(id) = state.run_id.clone() else {
        return;
    };
    state.parked.runs.push(Run {
        owner: state.owner.clone(),
        id,
        cancel: state.run_cancel.take(),
        progress: state.progress.take(),
        collection: state.runner_collection.clone(),
        folder: state.runner_folder.clone(),
        order: std::mem::take(&mut state.runner_order),
        skipped: std::mem::take(&mut state.runner_skipped),
    });
}

/// Shows the run of the project now chosen, if one still goes on there.
pub(super) fn resume(state: &mut HttpState) {
    let Some(at) = state
        .parked
        .runs
        .iter()
        .position(|run| run.owner == state.owner)
    else {
        return;
    };
    let run = state.parked.runs.remove(at);
    state.running = true;
    state.run_id = Some(run.id);
    state.run_cancel = run.cancel;
    state.progress = run.progress;
    state.runner_collection = run.collection;
    state.runner_folder = run.folder;
    state.runner_order = run.order;
    state.runner_skipped = run.skipped;
}
