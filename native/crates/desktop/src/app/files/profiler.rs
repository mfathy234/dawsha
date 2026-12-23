//! Profiler actions for the Files screen.

use super::testing_profiler::{
    profiler_counters_start, profiler_export, profiler_heap_diff, profiler_heap_take,
    profiler_open_trace, profiler_record_start, profiler_record_stop, profiler_refresh,
};
use super::{App, Msg};
use crate::files_ui::{FilesMsg, FilesState, ProfilerConfirm, ProfilerTab, ProfilerWork};
use iced::Task;

/// Stops the live counters, if they run.
pub(super) fn stop_counters(state: &mut FilesState) {
    state.profiler.counter_due = None;
    state.profiler.counter_read_pending = false;
    if state.profiler.counters_running {
        state.profiler.counters_running = false;
        if let Some(service) = &state.profiler.service {
            service.counters_stop();
        }
    }
}

/// Fetches what the open view still needs: live counters, the newest trace or the last heap change.
pub(super) fn show(state: &mut FilesState) -> Task<Msg> {
    let profiler = &state.profiler;
    if profiler.wants_counters() {
        return profiler_counters_start(state);
    }
    match profiler.stage {
        Some(ProfilerTab::Flame | ProfilerTab::Hot)
            if profiler.flame.is_none()
                && profiler.work.is_none()
                && profiler
                    .status
                    .as_ref()
                    .is_none_or(|status| status.recording.is_none()) =>
        {
            match profiler.traces.first().map(|trace| trace.id.clone()) {
                Some(id) => profiler_open_trace(state, id),
                None => Task::none(),
            }
        }
        Some(ProfilerTab::Heap) if profiler.heap_diff.is_none() && profiler.heaps.len() > 1 => {
            compare_at(state, None)
        }
        _ => Task::none(),
    }
}

/// Compares a snapshot, the newest by default, with the one before it.
fn compare_at(state: &mut FilesState, id: Option<&str>) -> Task<Msg> {
    let heaps = &state.profiler.heaps;
    let index = match id {
        Some(id) => heaps.iter().position(|heap| heap.id == id),
        None => heaps.len().checked_sub(1),
    };
    match index.filter(|index| *index > 0) {
        Some(index) => {
            let (before, after) = (heaps[index - 1].id.clone(), heaps[index].id.clone());
            profiler_heap_diff(state, before, after)
        }
        None => Task::none(),
    }
}

/// Applies profiler messages and returns a task when the message needs profiler handling.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    let task = match message {
        FilesMsg::ProfilerRefresh => {
            app.files.profiler.message = None;
            profiler_refresh(&mut app.files)
        }
        FilesMsg::ProfilerLoaded(status, processes, traces, heaps) => {
            let state = &mut app.files.profiler;
            state.busy = false;
            match status {
                Ok(value) => state.status = Some(value),
                Err(error) => state.message = Some(error),
            }
            match processes {
                Ok(value) => state.processes = value,
                Err(error) => {
                    state.processes.clear();
                    state.message = Some(error);
                }
            }
            if state.selected().is_none() {
                state.selected_pid = state
                    .processes
                    .iter()
                    .find(|process| process.run.is_some())
                    .or(state.processes.first())
                    .map(|process| process.pid);
            }
            state.traces = traces;
            state.heaps = heaps;
            let compare = std::mem::take(&mut state.compare_latest) && state.heaps.len() > 1;
            let shown = show(&mut app.files);
            if compare {
                Task::batch([shown, compare_at(&mut app.files, None)])
            } else {
                shown
            }
        }
        FilesMsg::ProfilerStage(stage) => {
            app.files.profiler.stage = stage;
            app.files.profiler.target_open = false;
            if stage != Some(ProfilerTab::Counters) {
                stop_counters(&mut app.files);
            }
            show(&mut app.files)
        }
        FilesMsg::ProfilerTargetToggle => {
            app.files.profiler.target_open = !app.files.profiler.target_open;
            Task::none()
        }
        FilesMsg::ProfilerSelect(pid) => {
            app.files.profiler.target_open = false;
            stop_counters(&mut app.files);
            app.files.profiler.counter_samples.clear();
            app.files.profiler.counters_note = None;
            app.files.profiler.selected_pid = Some(pid);
            show(&mut app.files)
        }
        FilesMsg::ProfilerPickTrace(id) => {
            if app.files.profiler.stage != Some(ProfilerTab::Hot) {
                app.files.profiler.stage = Some(ProfilerTab::Flame);
            }
            stop_counters(&mut app.files);
            profiler_open_trace(&mut app.files, id)
        }
        FilesMsg::ProfilerPickHeap(id) => {
            app.files.profiler.stage = Some(ProfilerTab::Heap);
            stop_counters(&mut app.files);
            compare_at(&mut app.files, Some(&id))
        }
        FilesMsg::ProfilerPause => {
            let paused = !app.files.profiler.paused;
            app.files.profiler.paused = paused;
            if paused {
                stop_counters(&mut app.files);
            }
            show(&mut app.files)
        }
        FilesMsg::ProfilerSearch(words) => {
            app.files.profiler.flame_search = words;
            Task::none()
        }
        FilesMsg::ProfilerPickNode(node) => {
            app.files.profiler.flame_selected = Some(node);
            Task::none()
        }
        FilesMsg::ProfilerZoom(node) => {
            app.files.profiler.flame_root = node;
            app.files.profiler.flame_selected = Some(node).filter(|node| *node != 0);
            Task::none()
        }
        FilesMsg::ProfilerEscape => {
            if app.files.profiler.stage == Some(ProfilerTab::Flame)
                && app.files.profiler.flame_root != 0
            {
                app.files.profiler.flame_root = 0;
                Task::none()
            } else {
                return update(app, FilesMsg::ProfilerStage(None));
            }
        }
        FilesMsg::ProfilerSort(sort) => {
            app.files.profiler.sort = sort;
            Task::none()
        }
        FilesMsg::ProfilerInstall(tool) => {
            app.files.profiler.confirm = Some(ProfilerConfirm::Install(tool));
            Task::none()
        }
        FilesMsg::ProfilerRecordCancel => {
            app.files.profiler.confirm = Some(ProfilerConfirm::Discard);
            Task::none()
        }
        FilesMsg::ProfilerConfirm(yes) => {
            let Some(confirm) = app.files.profiler.confirm.take() else {
                return Some(Task::none());
            };
            if !yes {
                return Some(Task::none());
            }
            let service = app.files.profiler.service();
            match confirm {
                ProfilerConfirm::Discard => crate::work::perform(
                    async move {
                        service.record_cancel();
                        Ok(())
                    },
                    |result| super::wrap(FilesMsg::ProfilerOperationDone(result)),
                ),
                ProfilerConfirm::Install(tool) => {
                    app.files.profiler.work = Some(ProfilerWork::Install(tool));
                    app.files.profiler.message = None;
                    crate::work::perform(async move { service.install(tool) }, move |result| {
                        super::wrap(FilesMsg::ProfilerInstalled(result.map_err(|error| {
                            format!("Could not install {}: {error}", tool.as_str())
                        })))
                    })
                }
            }
        }
        FilesMsg::ProfilerInstalled(result) => {
            app.files.profiler.work = None;
            app.files.profiler.message = result.err();
            profiler_refresh(&mut app.files)
        }
        FilesMsg::ProfilerCountersStart => profiler_counters_start(&mut app.files),
        FilesMsg::ProfilerCountersStarted(result) => {
            app.files.profiler.counters_starting = false;
            match result {
                Ok(()) => {
                    app.files.profiler.counters_running = true;
                    app.files.profiler.counter_samples.clear();
                    app.files.profiler.counter_seq = 0;
                    app.files.profiler.counter_due =
                        Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
                    let wanted = app.files.mode == crate::files_ui::FilesMode::Profiler
                        && app.files.profiler.stage == Some(ProfilerTab::Counters)
                        && !app.files.profiler.paused;
                    if !wanted {
                        stop_counters(&mut app.files);
                    }
                }
                Err(error) => {
                    app.files.profiler.counters_running = false;
                    app.files.profiler.counters_note = Some(error);
                }
            }
            Task::none()
        }
        FilesMsg::ProfilerCountersRead(read) => {
            app.files.profiler.counter_read_pending = false;
            if app.files.profiler.counters_running
                && app.files.profiler.apply_counter_read(read)
                && app.files.mode == crate::files_ui::FilesMode::Profiler
            {
                app.files.profiler.counter_due =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
            }
            Task::none()
        }
        FilesMsg::ProfilerCountersStop => {
            stop_counters(&mut app.files);
            Task::none()
        }
        FilesMsg::ProfilerRecordStart => profiler_record_start(&mut app.files),
        FilesMsg::ProfilerRecordStarted(result) => {
            app.files.profiler.work = None;
            match result {
                Ok(()) => {
                    stop_counters(&mut app.files);
                    app.files.profiler.stage = Some(ProfilerTab::Flame);
                    app.files.profiler.opened_trace = None;
                    app.files.profiler.flame = None;
                }
                Err(error) => app.files.profiler.message = Some(error),
            }
            profiler_refresh(&mut app.files)
        }
        FilesMsg::ProfilerRecordStop => profiler_record_stop(&mut app.files),
        FilesMsg::ProfilerOpenTrace(id) => profiler_open_trace(&mut app.files, id),
        FilesMsg::ProfilerTraceOpened(result) => {
            let stopped = app.files.profiler.work == Some(ProfilerWork::Stop);
            if stopped {
                app.files.profiler.work = None;
                app.files.profiler.stage = Some(ProfilerTab::Flame);
            }
            match result {
                Ok(opened) => {
                    app.files.profiler.message = None;
                    app.files.profiler.apply_trace(opened);
                    profiler_refresh(&mut app.files)
                }
                Err(error) => {
                    app.files.profiler.message = Some(error);
                    if stopped {
                        profiler_refresh(&mut app.files)
                    } else {
                        Task::none()
                    }
                }
            }
        }
        FilesMsg::ProfilerFrameHovered(frame) => {
            app.files.profiler.hovered_frame = frame.clone();
            Task::none()
        }
        FilesMsg::ProfilerFrameSelected(frame) => {
            let Some(folder) = app.files.folder.as_deref() else {
                return Some(Task::none());
            };
            if let Some(source) =
                dawsha_profiler::source::resolve_source(std::path::Path::new(folder), &frame)
            {
                let root = std::fs::canonicalize(folder);
                let target = root
                    .as_ref()
                    .ok()
                    .and_then(|root| std::fs::canonicalize(root.join(&source.path)).ok());
                if let (Ok(root), Some(target)) = (root, target) {
                    if target.starts_with(&root) && target.is_file() {
                        if let Ok(relative) = target.strip_prefix(root) {
                            app.files.profiler.stage = None;
                            return Some(Task::done(Msg::Files(FilesMsg::Open(
                                relative.to_string_lossy().replace('\\', "/"),
                                usize::try_from(source.line).ok(),
                            ))));
                        }
                    }
                }
            }
            Task::none()
        }
        FilesMsg::ProfilerHeapTake => profiler_heap_take(&mut app.files),
        FilesMsg::ProfilerHeapDiff(before, after) => {
            profiler_heap_diff(&mut app.files, before, after)
        }
        FilesMsg::ProfilerHeapDiffLoaded(before, after, result) => {
            app.files.profiler.heap_diff_ids = Some((before, after));
            match result {
                Ok(diff) => {
                    app.files.profiler.heap_diff = Some(diff);
                    app.files.profiler.message = None;
                }
                Err(error) => {
                    app.files.profiler.heap_diff = None;
                    app.files.profiler.message = Some(error);
                }
            }
            Task::none()
        }
        FilesMsg::ProfilerExport(id, hot) => profiler_export(&mut app.files, id, hot),
        FilesMsg::ProfilerHeapTaken(result) => {
            app.files.profiler.work = None;
            app.files.profiler.compare_latest = result.is_ok();
            app.files.profiler.message = result.err();
            profiler_refresh(&mut app.files)
        }
        FilesMsg::ProfilerOperationDone(result) => {
            app.files.profiler.busy = false;
            app.files.profiler.message = result.err();
            profiler_refresh(&mut app.files)
        }
        _ => return None,
    };
    Some(task)
}
