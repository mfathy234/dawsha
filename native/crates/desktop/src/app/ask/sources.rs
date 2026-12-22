//! Builds each question when its button is pressed, from what is on screen then.

use super::{ask, App, Msg};
use crate::ask_agent;
use iced::Task;

/// The profiler's question: the CPU hot spots of the open trace, else what grew between two heaps.
pub(in crate::app) fn profiler(app: &mut App) -> Task<Msg> {
    let state = &app.files.profiler;
    let target = state
        .selected_pid
        .and_then(|pid| state.processes.iter().find(|process| process.pid == pid))
        .map_or_else(
            || "this .NET process".to_string(),
            |process| process.name.clone(),
        );
    let cpu = || ask_agent::cpu_prompt(&target, state.flame.as_ref());
    let heap = || ask_agent::heap_prompt(&target, state.heap_diff.as_ref());
    let prompt = if state.stage == Some(crate::files_ui::ProfilerTab::Heap) {
        heap()
    } else {
        cpu().or_else(heap)
    };
    let Some(prompt) = prompt else {
        app.status = "Open a trace or compare two heap snapshots first.".into();
        return Task::none();
    };
    let folder = app.files.folder.clone();
    ask(app, prompt, folder, false)
}

/// The failed query and its error, with secrets masked.
pub(in crate::app) fn db_error(app: &mut App) -> Task<Msg> {
    let Some(doc) = app.db.active_doc() else {
        return Task::none();
    };
    let Some(error) = &doc.error else {
        return Task::none();
    };
    let prompt = ask_agent::format_query_error_message(&doc.editor.text(), &error.message);
    let folder = app.settings.folder.clone();
    ask(app, prompt, folder, false)
}
