//! Test discovery, test runs, profiler captures, and profiler exports for Files.

use super::wrap;
use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState, ProfilerWork};
use dawsha_testing::model::{TestRunRequest, TestScope};
use iced::Task;

/// Handles test discovery, runs, cancellation, and coverage messages.
pub(super) fn update(app: &mut crate::app::App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::TestingDiscover => return Some(testing_discover(&mut app.files)),
        FilesMsg::TestingRunAll => return Some(testing_run(&mut app.files, None)),
        FilesMsg::TestingRunOne(id) => return Some(testing_run(&mut app.files, Some(vec![id]))),
        FilesMsg::TestingRunFailed => {
            let ids = app.files.testing.failed_ids();
            return Some(testing_run(&mut app.files, Some(ids)));
        }
        FilesMsg::TestingCancel => {
            if let (Some(service), Some(run_id)) =
                (&app.files.testing.service, &app.files.testing.run_id)
            {
                service.cancel(run_id);
            }
        }
        FilesMsg::TestingCoverage(enabled) => app.files.testing.coverage = enabled,
        FilesMsg::TestingFilter(filter) => {
            app.files.editor_focus = false;
            app.files.testing.filter = filter;
        }
        FilesMsg::TestingRow(key) => return Some(press_row(app, key)),
        FilesMsg::TestingRunMany(ids) => return Some(testing_run(&mut app.files, Some(ids))),
        FilesMsg::TestingRerunOnSave(on) => {
            crate::app::prefs::change_settings(app, |settings| {
                settings.files_tests_rerun = on;
            });
        }
        FilesMsg::TestingSaved(path) => {
            if !app.settings.files_tests_rerun {
                return Some(Task::none());
            }
            app.files.testing.saved.push(path);
            app.files.testing.save_turn += 1;
            let turn = app.files.testing.save_turn;
            return Some(crate::work::perform(
                async { tokio::time::sleep(RERUN_DELAY).await },
                move |()| wrap(FilesMsg::TestingRerunDue(turn)),
            ));
        }
        FilesMsg::TestingRerunDue(turn) => {
            let testing = &mut app.files.testing;
            if turn != testing.save_turn || testing.running || testing.saved.is_empty() {
                return Some(Task::none());
            }
            let saved = std::mem::take(&mut testing.saved);
            let ids = testing.ids_in_files(&saved);
            if !ids.is_empty() {
                return Some(testing_run(&mut app.files, Some(ids)));
            }
            let source = saved
                .iter()
                .any(|path| dawsha_debug::run_service::is_source_file(path));
            if testing.has_run && source {
                let last = testing.last_run.clone();
                return Some(testing_run(&mut app.files, last));
            }
        }
        FilesMsg::TestingDiscovered(result) => {
            app.files.testing.discovering = false;
            match result {
                Ok(discovery) => {
                    app.files.testing.add_tests(discovery.tests);
                    app.files.testing.message = if discovery.truncated {
                        Some("The test list was shortened.".into())
                    } else {
                        None
                    };
                }
                Err(error) => app.files.testing.message = Some(error),
            }
        }
        FilesMsg::TestingEvent(event) => {
            let load_coverage = event.done.as_ref().is_some_and(|done| done.coverage);
            let passed = app.files.testing.run_id.as_deref() == Some(event.run_id.as_str())
                && event
                    .done
                    .as_ref()
                    .is_some_and(|done| done.ok && !done.cancelled && done.error.is_none());
            let over = event.done.as_ref().is_some_and(|done| !done.cancelled);
            app.files.testing.apply_event(event);
            let testing = &app.files.testing;
            if passed && !testing.results.is_empty() && testing.failed_ids().is_empty() {
                crate::app::pip_life::happened(app, crate::pip_life::PipEvent::TestsPassed);
            } else if over && !testing.failed_ids().is_empty() {
                crate::app::pip_play::worried(app);
            }
            if load_coverage {
                let totals = testing_coverage(&mut app.files);
                let lines = app
                    .files
                    .active_path()
                    .map(str::to_string)
                    .map_or_else(Task::none, |path| super::editor_actions::refresh(app, path));
                return Some(Task::batch([totals, lines]));
            }
        }
        FilesMsg::TestingCoverageLoaded(lines) => app.files.testing.set_coverage_lines(&lines),
        _ => return None,
    }
    Some(Task::none())
}

/// A second press on a test within this opens it.
const DOUBLE_PRESS: std::time::Duration = std::time::Duration::from_millis(400);
const RERUN_DELAY: std::time::Duration = std::time::Duration::from_millis(800);

fn press_row(app: &mut crate::app::App, key: String) -> Task<Msg> {
    let testing = &mut app.files.testing;
    let test = testing.tests.iter().find(|test| test.id == key).cloned();
    let again = testing
        .pressed
        .as_ref()
        .is_some_and(|(held, at)| *held == key && at.elapsed() < DOUBLE_PRESS);
    testing.pressed = Some((key.clone(), std::time::Instant::now()));
    testing.selected.clone_from(&key);
    let Some(test) = test else {
        if !testing.collapsed.remove(&key) {
            testing.collapsed.insert(key);
        }
        return Task::none();
    };
    if again {
        let line = test.line.and_then(|line| usize::try_from(line).ok());
        return test.file.map_or_else(Task::none, |file| {
            Task::done(wrap(FilesMsg::Open(file, line)))
        });
    }
    if testing.running {
        return Task::none();
    }
    testing_run(&mut app.files, Some(vec![key]))
}

pub(super) fn profiler_refresh(state: &mut FilesState) -> Task<Msg> {
    let Some(folder) = state.folder.clone() else {
        state.profiler.message = Some("Open a project to profile it.".into());
        return Task::none();
    };
    state.profiler.loaded_folder = Some(folder);
    state.profiler.busy = true;
    let service = state.profiler.service();
    crate::work::perform(
        async move {
            (
                Ok(service.status()),
                service.processes(),
                service.traces(),
                service.heap_list(),
            )
        },
        |(status, processes, traces, heaps)| {
            wrap(FilesMsg::ProfilerLoaded(status, processes, traces, heaps))
        },
    )
}

pub(super) fn testing_coverage(state: &mut FilesState) -> Task<Msg> {
    let service = state.testing.service();
    let Some(folder) = state.folder.clone() else {
        return Task::none();
    };
    let files: Vec<String> = state
        .testing
        .tests
        .iter()
        .filter_map(|test| test.file.clone())
        .collect();
    crate::work::perform(
        async move {
            let mut lines = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for path in files {
                if seen.insert(path.clone()) {
                    if let Ok(report) = service.coverage(&folder, &path) {
                        lines.extend(report.lines);
                    }
                }
            }
            lines
        },
        |lines| wrap(FilesMsg::TestingCoverageLoaded(lines)),
    )
}

pub(super) fn profiler_counters_start(state: &mut FilesState) -> Task<Msg> {
    let Some(pid) = state.profiler.selected_pid else {
        return Task::none();
    };
    let service = state.profiler.service();
    state.profiler.counters_starting = true;
    state.profiler.counters_note = None;
    crate::work::perform(async move { service.counters_start(pid) }, |result| {
        wrap(FilesMsg::ProfilerCountersStarted(result))
    })
}

pub(super) fn profiler_record_start(state: &mut FilesState) -> Task<Msg> {
    let Some(process) = state
        .profiler
        .selected_pid
        .and_then(|pid| {
            state
                .profiler
                .processes
                .iter()
                .find(|process| process.pid == pid)
        })
        .cloned()
    else {
        state.profiler.message = Some("Pick a process before recording a trace.".into());
        return Task::none();
    };
    let service = state.profiler.service();
    state.profiler.work = Some(ProfilerWork::Record);
    state.profiler.message = None;
    crate::work::perform(
        async move { service.record_start(process.pid, &process.name) },
        |result| wrap(FilesMsg::ProfilerRecordStarted(result)),
    )
}

pub(super) fn profiler_record_stop(state: &mut FilesState) -> Task<Msg> {
    let service = state.profiler.service();
    state.profiler.work = Some(ProfilerWork::Stop);
    state.profiler.message = Some("Finishing the trace…".into());
    crate::work::perform(async move { service.record_stop() }, |result| {
        wrap(FilesMsg::ProfilerTraceOpened(result))
    })
}

pub(super) fn profiler_open_trace(state: &mut FilesState, id: String) -> Task<Msg> {
    let service = state.profiler.service();
    state.profiler.message = Some("Reading the trace…".into());
    crate::work::perform(async move { service.open_trace(&id) }, |result| {
        wrap(FilesMsg::ProfilerTraceOpened(result))
    })
}

pub(super) fn profiler_heap_take(state: &mut FilesState) -> Task<Msg> {
    let Some(process) = state
        .profiler
        .selected_pid
        .and_then(|pid| {
            state
                .profiler
                .processes
                .iter()
                .find(|process| process.pid == pid)
        })
        .cloned()
    else {
        state.profiler.message = Some("Pick a process before taking a heap snapshot.".into());
        return Task::none();
    };
    let service = state.profiler.service();
    state.profiler.work = Some(ProfilerWork::Heap);
    state.profiler.message = None;
    crate::work::perform(
        async move { service.heap_take(process.pid, &process.name).map(|_| ()) },
        |result| wrap(FilesMsg::ProfilerHeapTaken(result)),
    )
}

pub(super) fn profiler_heap_diff(
    state: &mut FilesState,
    before: String,
    after: String,
) -> Task<Msg> {
    let service = state.profiler.service();
    let before_result = before.clone();
    let after_result = after.clone();
    crate::work::perform(
        async move { service.heap_diff(&before, &after) },
        move |result| {
            wrap(FilesMsg::ProfilerHeapDiffLoaded(
                before_result,
                after_result,
                result,
            ))
        },
    )
}

pub(super) fn profiler_export(state: &mut FilesState, id: String, hot: bool) -> Task<Msg> {
    let service = state.profiler.service();
    crate::work::perform(
        async move {
            let (title, file) = if hot {
                ("Export hot paths", format!("{id}.csv"))
            } else {
                ("Export trace", format!("{id}.speedscope.json"))
            };
            let Some(target) = rfd::AsyncFileDialog::new()
                .set_title(title)
                .set_file_name(file)
                .save_file()
                .await
            else {
                return Ok(());
            };
            service.export_to(
                &id,
                if hot {
                    dawsha_profiler::service::ExportKind::Hot
                } else {
                    dawsha_profiler::service::ExportKind::Trace
                },
                target.path(),
            )
        },
        |result| wrap(FilesMsg::ProfilerOperationDone(result)),
    )
}

pub(super) fn testing_discover(state: &mut FilesState) -> Task<Msg> {
    let Some(folder) = state.folder.clone() else {
        state.testing.message = Some("Choose a folder first.".to_owned());
        return Task::none();
    };
    state.testing.discovering = true;
    state.testing.message = Some("Discovering tests…".to_owned());
    let service = state.testing.service();
    crate::work::perform(async move { service.discover(&folder) }, |result| {
        wrap(FilesMsg::TestingDiscovered(result))
    })
}

pub(super) fn testing_run(state: &mut FilesState, ids: Option<Vec<String>>) -> Task<Msg> {
    let Some(folder) = state.folder.clone() else {
        state.testing.message = Some("Choose a folder first.".to_owned());
        return Task::none();
    };
    if ids.as_ref().is_some_and(Vec::is_empty) {
        state.testing.message = Some("There are no failed tests to run.".to_owned());
        return Task::none();
    }
    let run_id = format!("native-{}", crate::services_ui::now_millis());
    let scope = ids.clone().map_or(TestScope::All, TestScope::Ids);
    let running: Vec<String> = ids.clone().unwrap_or_else(|| {
        state
            .testing
            .tests
            .iter()
            .map(|test| test.id.clone())
            .collect()
    });
    state.testing.last_run.clone_from(&ids);
    state.testing.has_run = true;
    let tests = ids.map_or_else(
        || state.testing.tests.clone(),
        |selected| {
            state
                .testing
                .tests
                .iter()
                .filter(|test| selected.contains(&test.id))
                .cloned()
                .collect()
        },
    );
    let request = TestRunRequest {
        folder,
        run_id: run_id.clone(),
        scope,
        coverage: state.testing.coverage,
        tests,
        whole_files: Vec::new(),
    };
    let service = state.testing.service();
    state.testing.running = true;
    state.testing.run_id = Some(run_id.clone());
    state.testing.results.retain(|id, _| !running.contains(id));
    state.testing.pending = running.into_iter().collect();
    state.testing.message = Some("Running the tests".to_owned());
    crate::work::perform(async move { service.run(request) }, move |result| {
        let done = result.err().map(|error| dawsha_testing::model::RunDone {
            ok: false,
            cancelled: false,
            error: Some(error),
            coverage: false,
        });
        wrap(FilesMsg::TestingEvent(dawsha_testing::model::TestEvent {
            run_id,
            done,
            ..dawsha_testing::model::TestEvent::default()
        }))
    })
}
