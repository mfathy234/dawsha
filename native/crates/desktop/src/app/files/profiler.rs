//! Profiler actions for the Files screen.

use super::testing_profiler::{
    profiler_counters_start, profiler_export, profiler_heap_diff, profiler_heap_take,
    profiler_open_trace, profiler_record_start, profiler_record_stop, profiler_refresh,
};
use super::{App, Msg};
use crate::files_ui::FilesMsg;
use iced::Task;

/// Applies profiler messages and returns a task when the message needs profiler handling.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    let task = match message {
        FilesMsg::ProfilerRefresh => profiler_refresh(&mut app.files),
        FilesMsg::ProfilerLoaded(status, processes, traces, heaps) => {
            app.files.profiler.busy = false;
            match status {
                Ok(value) => app.files.profiler.status = Some(value),
                Err(error) => app.files.profiler.message = Some(error),
            }
            match processes {
                Ok(value) => {
                    app.files.profiler.processes = value;
                    if app.files.profiler.selected_pid.is_some_and(|pid| {
                        !app.files
                            .profiler
                            .processes
                            .iter()
                            .any(|process| process.pid == pid)
                    }) {
                        app.files.profiler.selected_pid = None;
                    }
                }
                Err(error) => app.files.profiler.message = Some(error),
            }
            app.files.profiler.traces = traces;
            app.files.profiler.heaps = heaps;
            app.files.profiler.refresh_ask_prompt();
            Task::none()
        }
        FilesMsg::ProfilerInstall(tool) => {
            let service = app.files.profiler.service();
            app.files.profiler.busy = true;
            Task::perform(async move { service.install(tool) }, |result| {
                super::wrap(FilesMsg::ProfilerInstalled(result))
            })
        }
        FilesMsg::ProfilerSelect(pid) => {
            let restart = app.files.profiler.counters_running;
            app.files.profiler.selected_pid = Some(pid);
            app.files.profiler.refresh_ask_prompt();
            if restart {
                if let Some(service) = &app.files.profiler.service {
                    service.counters_stop();
                }
                app.files.profiler.counters_running = false;
                app.files.profiler.counter_due = None;
                app.files.profiler.counter_read_pending = false;
                profiler_counters_start(&mut app.files)
            } else {
                Task::none()
            }
        }
        FilesMsg::ProfilerInstalled(result) => {
            app.files.profiler.busy = false;
            app.files.profiler.message = result
                .err()
                .or_else(|| Some("Profiler tool installed.".into()));
            profiler_refresh(&mut app.files)
        }
        FilesMsg::ProfilerCountersStart => profiler_counters_start(&mut app.files),
        FilesMsg::ProfilerCountersStarted(result) => {
            match result {
                Ok(()) => {
                    app.files.profiler.counters_running = true;
                    app.files.profiler.counter_samples.clear();
                    app.files.profiler.counter_seq = 0;
                    app.files.profiler.counter_due =
                        Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
                    app.files.profiler.message =
                        Some("Live counters are updating every second.".into());
                }
                Err(error) => {
                    app.files.profiler.counters_running = false;
                    app.files.profiler.message = Some(error);
                }
            }
            app.files.profiler.refresh_ask_prompt();
            Task::none()
        }
        FilesMsg::ProfilerCountersRead(read) => {
            app.files.profiler.counter_read_pending = false;
            if app.files.profiler.apply_counter_read(read)
                && app.files.mode == crate::files_ui::FilesMode::Profiler
            {
                app.files.profiler.counter_due =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
            }
            Task::none()
        }
        FilesMsg::ProfilerCountersStop => {
            app.files.profiler.counters_running = false;
            app.files.profiler.counter_due = None;
            if let Some(service) = &app.files.profiler.service {
                service.counters_stop();
            }
            Task::none()
        }
        FilesMsg::ProfilerRecordStart => profiler_record_start(&mut app.files),
        FilesMsg::ProfilerRecordStop => profiler_record_stop(&mut app.files),
        FilesMsg::ProfilerRecordCancel => {
            let service = app.files.profiler.service();
            Task::perform(
                async move {
                    service.record_cancel();
                    Ok(())
                },
                |result| super::wrap(FilesMsg::ProfilerOperationDone(result)),
            )
        }
        FilesMsg::ProfilerOpenTrace(id) => profiler_open_trace(&mut app.files, id),
        FilesMsg::ProfilerTraceOpened(result) => match result {
            Ok(opened) => {
                app.files.profiler.message = None;
                app.files.profiler.apply_trace(opened);
                app.files.profiler.busy = false;
                profiler_refresh(&mut app.files)
            }
            Err(error) => {
                app.files.profiler.message = Some(error);
                Task::none()
            }
        },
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
                Err(error) => app.files.profiler.message = Some(error),
            }
            Task::none()
        }
        FilesMsg::ProfilerExport(id, hot) => profiler_export(&mut app.files, id, hot),
        FilesMsg::ProfilerOperationDone(result) => {
            app.files.profiler.busy = false;
            app.files.profiler.message = result.err();
            profiler_refresh(&mut app.files)
        }
        _ => return None,
    };
    Some(task)
}
