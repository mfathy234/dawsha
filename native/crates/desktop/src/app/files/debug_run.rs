//! Run, stop, restart and approval actions for the Files panel.

use super::super::{App, Msg};
use super::debug_runtime::DebugRuntime;
use crate::files_ui::FilesMsg;
use dawsha_debug::model::{DebugEvent, DebugTestTarget, RunMode, RunOptions, RunOutcome};
#[path = "debug_inspect.rs"]
mod inspect;
use iced::Task;
use std::sync::Arc;

/// Applies service events and run controls for the Files panel.
pub(super) fn update(app: &mut App, message: &FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::DebugRun => Some(start(app, RunMode::Run)),
        FilesMsg::DebugStart => Some(start(app, RunMode::Debug)),
        FilesMsg::DebugFileSaved(folder, path) => {
            if dawsha_debug::run_service::is_source_file(path) {
                let state = if app.files.shows_folder(Some(folder)) {
                    Some(&mut app.files)
                } else {
                    app.files.hidden_state_mut(folder)
                };
                if let Some(state) = state {
                    for run_app in &mut state.debug.apps {
                        if run_app.folder == *folder
                            && run_app.mode == RunMode::Debug
                            && matches!(
                                run_app.status,
                                dawsha_debug::model::AppStatus::Building
                                    | dawsha_debug::model::AppStatus::Starting
                                    | dawsha_debug::model::AppStatus::Running
                                    | dawsha_debug::model::AppStatus::Stopping
                            )
                        {
                            run_app.restart_needed = true;
                            state.debug.restart_later.remove(&run_app.id);
                        }
                    }
                }
                if let Some(runtime) = app.debug_runtime.as_ref() {
                    runtime.run.file_saved(folder, path);
                }
            }
            Some(if app.files.folder.as_ref() == Some(folder) {
                Task::done(Msg::Files(FilesMsg::TestingSaved(path.clone())))
            } else {
                Task::none()
            })
        }
        FilesMsg::TestingDebug(id) => Some(debug_test(app, id)),
        FilesMsg::DebugHot => Some(start(app, RunMode::Hot)),
        FilesMsg::DebugNextPort => Some(retry_next_port(app)),
        FilesMsg::DebugStopPortOwner => {
            app.files.debug.confirm_stop_owner = true;
            Some(Task::none())
        }
        FilesMsg::DebugConfirmStopOwner(false) => {
            app.files.debug.confirm_stop_owner = false;
            Some(Task::none())
        }
        FilesMsg::DebugConfirmStopOwner(true) => Some(stop_port_owner(app)),
        FilesMsg::DebugPortOwnerStopped(result) => {
            app.files.debug.confirm_stop_owner = false;
            match result {
                Ok(true) => Some(start(
                    app,
                    app.files.debug.pending_mode.unwrap_or(RunMode::Run),
                )),
                Ok(false) => {
                    app.files.debug.error = Some("The process no longer owns this port.".into());
                    Some(Task::none())
                }
                Err(error) => {
                    app.files.debug.error = Some(error.clone());
                    Some(Task::none())
                }
            }
        }
        FilesMsg::DebugStop => Some(stop(app)),
        FilesMsg::DebugStopApp(id) => Some(stop_app(app, id.clone())),
        FilesMsg::DebugRestartApp(id) => Some(restart_app(app, id.clone())),
        FilesMsg::DebugShowOutput(id) => {
            app.files.debug.running_open = false;
            app.files.debug.output_app = Some(id.clone());
            app.files.debug.output.clear();
            app.files.debug.output_key = None;
            app.files.bottom_panel = crate::files_ui::FilesBottomPanel::Run;
            app.files.bottom_panel_open = true;
            Some(poll(app))
        }
        FilesMsg::DebugRunningToggle => {
            app.files.debug.running_open = !app.files.debug.running_open;
            Some(Task::none())
        }
        FilesMsg::DebugRestartLater(id) => {
            app.files.debug.restart_later.insert(id.clone());
            Some(Task::none())
        }
        FilesMsg::DebugOpenUrl(url) => {
            if let Err(error) = crate::external::open_web_url(url) {
                app.files.debug.error = Some(error);
            }
            Some(Task::none())
        }
        FilesMsg::DebugAskStopAll => {
            app.files.debug.running_open = false;
            app.files.debug.confirm_stop_all = app.files.debug.apps.iter().any(app_is_active);
            Some(Task::none())
        }
        FilesMsg::DebugConfirmStopAll(false) => {
            app.files.debug.confirm_stop_all = false;
            Some(Task::none())
        }
        FilesMsg::DebugConfirmStopAll(true) => {
            app.files.debug.confirm_stop_all = false;
            Some(stop_all(app))
        }
        FilesMsg::DebugStopAllDone(folder, result) => {
            if app.files.folder.as_deref() == Some(folder.as_str()) {
                if let Err(error) = result {
                    app.files.debug.error = Some(error.clone());
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugRestart => Some(restart(app)),
        FilesMsg::DebugPoll => Some(poll(app)),
        FilesMsg::DebugEvent(event) => {
            app.files.debug.apply_event(event.clone());
            if let DebugEvent::Session(session) = event {
                if session.state == dawsha_debug::model::SessionState::Paused {
                    return Some(inspect::load_stack(app, session.id.clone()));
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugEvents(events) => {
            let folder = app.files.folder.as_deref();
            let paused = events.iter().find_map(|event| match event {
                DebugEvent::Session(session)
                    if folder == Some(session.folder.as_str())
                        && session.state == dawsha_debug::model::SessionState::Paused =>
                {
                    Some(session.id.clone())
                }
                _ => None,
            });
            let shown = app.files.debug.output_key.clone();
            let mut changed = false;
            for event in events {
                changed |= match event {
                    DebugEvent::Apps(apps) => !apps
                        .iter()
                        .filter(|app| folder == Some(app.folder.as_str()))
                        .eq(app.files.debug.apps.iter()),
                    DebugEvent::Output { .. } => false,
                    _ => true,
                };
                let relevant = match event {
                    DebugEvent::Apps(apps) => DebugEvent::Apps(
                        apps.iter()
                            .filter(|app| folder == Some(app.folder.as_str()))
                            .cloned()
                            .collect(),
                    ),
                    DebugEvent::Session(session) if folder != Some(session.folder.as_str()) => {
                        continue
                    }
                    DebugEvent::Output { app_id, .. }
                        if !app.files.debug.apps.iter().any(|app| app.id == *app_id) =>
                    {
                        continue
                    }
                    other => other.clone(),
                };
                app.files.debug.apply_event(relevant);
            }
            app.redraw.main |= changed || app.files.debug.output_key != shown;
            paused.map_or_else(
                || Some(Task::none()),
                |id| Some(inspect::load_stack(app, id)),
            )
        }
        FilesMsg::DebugStackLoaded(id, result) => {
            if app
                .files
                .debug
                .session
                .as_ref()
                .is_some_and(|session| session.id == *id)
            {
                match result {
                    Ok(page) => {
                        app.files.debug.stack = page.frames.clone();
                        app.files.debug.selected_frame = (!page.frames.is_empty()).then_some(0);
                        app.files.debug.error = None;
                        if let Some(frame) = page.frames.first() {
                            return Some(inspect::load_scopes(app, id.clone(), frame.id, 0));
                        }
                    }
                    Err(error) => app.files.debug.error = Some(error.clone()),
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugScopesLoaded(id, frame, result) => {
            if app
                .files
                .debug
                .session
                .as_ref()
                .is_some_and(|session| session.id == *id)
                && app.files.debug.selected_frame == Some(*frame)
            {
                match result {
                    Ok(scopes) => {
                        app.files.debug.scopes = scopes
                            .iter()
                            .cloned()
                            .map(|scope| (scope, Vec::new()))
                            .collect();
                    }
                    Err(error) => app.files.debug.error = Some(error.clone()),
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugVariablesLoaded(id, reference, result) => {
            if app
                .files
                .debug
                .session
                .as_ref()
                .is_some_and(|session| session.id == *id)
            {
                match result {
                    Ok(page) => {
                        if let Some((_, items)) = app
                            .files
                            .debug
                            .scopes
                            .iter_mut()
                            .find(|(scope, _)| scope.reference == *reference)
                        {
                            *items = page.items.clone();
                        }
                    }
                    Err(error) => app.files.debug.error = Some(error.clone()),
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugExpandedLoaded(id, reference, result) => {
            if app
                .files
                .debug
                .session
                .as_ref()
                .is_some_and(|session| session.id == *id)
            {
                match result {
                    Ok(page) => {
                        if let Some((_, items)) = app
                            .files
                            .debug
                            .expanded
                            .iter_mut()
                            .find(|(key, _)| key == reference)
                        {
                            *items = page.items.clone();
                        } else {
                            app.files
                                .debug
                                .expanded
                                .push((*reference, page.items.clone()));
                        }
                    }
                    Err(error) => app.files.debug.error = Some(error.clone()),
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugEvaluated(id, result) => {
            if app
                .files
                .debug
                .session
                .as_ref()
                .is_some_and(|session| session.id == *id)
            {
                app.files.debug.watch_result = Some(match result {
                    Ok(value) => value.error.clone().unwrap_or_else(|| value.value.clone()),
                    Err(error) => error.clone(),
                });
            }
            Some(Task::none())
        }
        FilesMsg::DebugInstallDone(result) => {
            let installed = result.is_ok();
            if let Err(error) = result {
                app.files.debug.error = Some(error.clone());
            }
            if installed {
                app.files.debug.missing_toolchain = None;
                app.files.debug.install_progress = None;
                if let Some(config_id) = app.files.debug.pending_config.take() {
                    let mode = app.files.debug.pending_mode.unwrap_or(RunMode::Debug);
                    return Some(start_id(app, config_id, mode));
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugOutcome(result) => {
            app.files.debug.starting = false;
            // The questions and failures a start can end in are answered in the Run panel.
            if matches!(
                result,
                Ok(RunOutcome::NeedsTrust(_)
                    | RunOutcome::DebuggerMissing { .. }
                    | RunOutcome::PortInUse { .. }
                    | RunOutcome::BuildFailed { .. })
                    | Err(_)
            ) {
                app.files.bottom_panel = crate::files_ui::FilesBottomPanel::Run;
                app.files.bottom_panel_open = true;
            }
            match result {
                Ok(RunOutcome::NeedsTrust(prompt)) => {
                    app.files.debug.trust_prompt = Some(prompt.clone())
                }
                Ok(RunOutcome::DebuggerMissing { toolchain }) => {
                    app.files.debug.missing_toolchain = Some(toolchain.clone());
                    app.files.debug.pending_config = app.files.debug.selected.clone();
                }
                Ok(RunOutcome::PortInUse { port, owner, .. }) => {
                    app.files.debug.port_failure = Some((*port, owner.clone()));
                    app.files.debug.error = Some(format!("Port {port} is already in use."));
                }
                Ok(RunOutcome::BuildFailed { problems, .. }) => {
                    let folder = app.files.folder.as_deref();
                    let diagnostics = folder.map_or_else(Vec::new, |folder| {
                        crate::run_output::build_diagnostics(folder, problems)
                    });
                    let old = std::mem::take(&mut app.files.build_diagnostics);
                    app.files.diagnostics.retain(|item| !old.contains(item));
                    app.files.build_diagnostics = diagnostics.clone();
                    app.files.diagnostics.extend(diagnostics);
                    app.files.debug.error = Some(format!(
                        "The build failed with {} problem(s).",
                        problems.len()
                    ));
                }
                Ok(RunOutcome::Error(error)) | Err(error) => {
                    app.files.debug.error = Some(error.clone())
                }
                Ok(RunOutcome::Ok(_)) => {
                    app.files.debug.port_failure = None;
                    app.files.debug.confirm_stop_owner = false;
                    let old = std::mem::take(&mut app.files.build_diagnostics);
                    app.files.diagnostics.retain(|item| !old.contains(item));
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugTrust => Some(trust(app)),
        FilesMsg::DebugTrustCancel => {
            app.files.debug.trust_prompt = None;
            Some(Task::none())
        }
        FilesMsg::DebugInstall => Some(install(app)),
        FilesMsg::DebugInstallCancel => {
            if let Some(runtime) = app.debug_runtime.as_ref() {
                if let Some(tool) = app.files.debug.missing_toolchain.as_ref() {
                    runtime.toolchain.cancel(tool.id);
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugControl(control) => Some(inspect::control(app, *control)),
        FilesMsg::DebugFrame(index) => Some(inspect::select_frame(app, *index)),
        FilesMsg::DebugScope(reference) => Some(inspect::load_variables(app, *reference)),
        FilesMsg::DebugExpand(reference) => Some(inspect::expand(app, *reference)),
        FilesMsg::DebugWatchText(value) => {
            app.files.debug.watch_text = value.clone();
            Some(Task::none())
        }
        FilesMsg::DebugEvaluate => Some(inspect::evaluate(app)),
        FilesMsg::DebugException(id) => Some(inspect::toggle_exception(app, id)),
        _ => None,
    }
}

fn start(app: &mut App, mode: RunMode) -> Task<Msg> {
    let Some(id) = app.files.debug.selected.clone() else {
        app.files.debug.error = Some("Choose a run configuration first.".into());
        return Task::none();
    };
    start_id(app, id, mode)
}

fn start_id(app: &mut App, id: String, mode: RunMode) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.debug.starting = true;
    app.files.debug.pending_mode = Some(mode);
    app.files.debug.error = None;
    app.files.debug.port_failure = None;
    app.files.debug.confirm_stop_owner = false;
    let runtime = DebugRuntime::for_app(app);
    crate::work::perform(
        async move { runtime.run.run(&folder, &id, mode, RunOptions::default()) },
        |result| Msg::Files(FilesMsg::DebugOutcome(Ok(result))),
    )
}

/// Runs one test under the debugger; the runners that have one are Vitest and Jest.
fn debug_test(app: &mut App, id: &str) -> Task<Msg> {
    use dawsha_debug::model::TestFramework as Runner;
    use dawsha_testing::model::TestFramework;
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let target = app
        .files
        .testing
        .tests
        .iter()
        .find(|test| test.id == id)
        .and_then(|test| {
            let framework = match test.framework {
                TestFramework::Vitest => Runner::Vitest,
                TestFramework::Jest => Runner::Jest,
                TestFramework::Dotnet | TestFramework::Pytest => return None,
            };
            Some(DebugTestTarget {
                framework,
                file: test.file.clone()?,
                name: test.name.clone(),
            })
        });
    let Some(target) = target else {
        app.files.testing.message =
            Some("Debugging a test works for Vitest and Jest tests with a known file.".to_string());
        return Task::none();
    };
    app.files.debug.starting = true;
    app.files.debug.pending_mode = Some(RunMode::Debug);
    app.files.debug.error = None;
    app.files.bottom_panel = crate::files_ui::FilesBottomPanel::Run;
    app.files.bottom_panel_open = true;
    let runtime = DebugRuntime::for_app(app);
    let options = RunOptions {
        test: Some(target),
        port: None,
    };
    crate::work::perform(
        async move { runtime.run.run(&folder, "test", RunMode::Debug, options) },
        |result| Msg::Files(FilesMsg::DebugOutcome(Ok(result))),
    )
}

fn retry_next_port(app: &mut App) -> Task<Msg> {
    let Some((port, _)) = app.files.debug.port_failure else {
        return Task::none();
    };
    let next = crate::run_output::next_port(port);
    let Some(id) = app.files.debug.selected.clone() else {
        return Task::none();
    };
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let mode = app.files.debug.pending_mode.unwrap_or(RunMode::Run);
    app.files.debug.starting = true;
    app.files.debug.error = None;
    app.files.debug.port_failure = None;
    let runtime = DebugRuntime::for_app(app);
    crate::work::perform(
        async move {
            runtime.run.run(
                &folder,
                &id,
                mode,
                RunOptions {
                    port: Some(next),
                    ..RunOptions::default()
                },
            )
        },
        |result| Msg::Files(FilesMsg::DebugOutcome(Ok(result))),
    )
}

fn stop_port_owner(app: &mut App) -> Task<Msg> {
    let Some((port, Some(owner))) = app.files.debug.port_failure.clone() else {
        return Task::none();
    };
    let runtime = DebugRuntime::for_app(app);
    crate::work::perform(
        async move { Ok(runtime.run.stop_port_owner(owner.pid, port)) },
        |result| Msg::Files(FilesMsg::DebugPortOwnerStopped(result)),
    )
}

fn latest(app: &App) -> Option<String> {
    let apps = &app.files.debug.apps;
    apps.iter()
        .rev()
        .find(|run| app_is_active(run))
        .map(|run| run.id.clone())
}

fn stop(app: &mut App) -> Task<Msg> {
    latest(app).map_or_else(Task::none, |id| stop_app(app, id))
}

fn stop_app(app: &mut App, app_id: String) -> Task<Msg> {
    app.files.debug.running_open = false;
    let runtime = DebugRuntime::for_app(app);
    crate::work::perform(
        async move { runtime.run.stop(&app_id).map_err(|error| error.to_string()) },
        |result| Msg::Files(FilesMsg::DebugChanged(String::new(), result)),
    )
}

fn stop_all(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let runtime = DebugRuntime::for_app(app);
    let result_folder = folder.clone();
    crate::work::perform(
        async move {
            runtime.run.stop_all(&folder);
            Ok(())
        },
        move |result| Msg::Files(FilesMsg::DebugStopAllDone(result_folder, result)),
    )
}

fn app_is_active(app: &dawsha_debug::model::RunApp) -> bool {
    matches!(
        app.status,
        dawsha_debug::model::AppStatus::Building
            | dawsha_debug::model::AppStatus::Starting
            | dawsha_debug::model::AppStatus::Running
            | dawsha_debug::model::AppStatus::Stopping
    )
}

fn restart(app: &mut App) -> Task<Msg> {
    latest(app).map_or_else(Task::none, |id| restart_app(app, id))
}

fn restart_app(app: &mut App, app_id: String) -> Task<Msg> {
    app.files.debug.running_open = false;
    app.files.debug.restart_later.remove(&app_id);
    app.files.debug.starting = true;
    let runtime = DebugRuntime::for_app(app);
    crate::work::perform(async move { runtime.run.restart(&app_id) }, |result| {
        Msg::Files(FilesMsg::DebugOutcome(Ok(result)))
    })
}

fn poll(app: &mut App) -> Task<Msg> {
    let Some(runtime) = app.debug_runtime.as_ref().map(Arc::clone) else {
        return Task::none();
    };
    let folder = app.files.folder.clone();
    let chosen = app.files.debug.output_app.clone();
    crate::work::perform(
        async move {
            let mut events = runtime.drain();
            let apps: Vec<_> = runtime
                .run
                .list()
                .into_iter()
                .filter(|app| folder.as_deref() == Some(app.folder.as_str()))
                .collect();
            let shown = apps
                .iter()
                .find(|app| chosen.as_deref() == Some(app.id.as_str()))
                .or(apps.last());
            if let Some(app) = shown {
                let app_id = app.id.clone();
                let (text, seq) = runtime.run.output(&app_id);
                events.push(DebugEvent::Apps(apps));
                if seq > 0 {
                    events.push(DebugEvent::Output {
                        app_id,
                        text,
                        category: dawsha_debug::model::OutputCategory::Stdout,
                        seq,
                    });
                }
            } else {
                events.push(DebugEvent::Apps(apps));
            }
            events
        },
        |events| Msg::Files(FilesMsg::DebugEvents(events)),
    )
}

fn trust(app: &mut App) -> Task<Msg> {
    let Some(prompt) = app.files.debug.trust_prompt.take() else {
        return Task::none();
    };
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let runtime = DebugRuntime::for_app(app);
    let mode = app.files.debug.pending_mode.unwrap_or(RunMode::Run);
    crate::work::perform(
        async move {
            if runtime
                .run
                .trust_config(&folder, &prompt.config_id, &prompt.hash)
            {
                runtime
                    .run
                    .run(&folder, &prompt.config_id, mode, RunOptions::default())
            } else {
                RunOutcome::Error(
                    "The configuration changed while approval was open. Review it and try again."
                        .into(),
                )
            }
        },
        |outcome| Msg::Files(FilesMsg::DebugOutcome(Ok(outcome))),
    )
}

fn install(app: &mut App) -> Task<Msg> {
    let Some(tool) = app
        .files
        .debug
        .missing_toolchain
        .as_ref()
        .map(|tool| tool.id)
    else {
        return Task::none();
    };
    let runtime = DebugRuntime::for_app(app);
    app.files.debug.install_progress = Some("Starting debugger install…".to_string());
    crate::work::perform(
        async move { runtime.toolchain.install(tool).map(|_| ()) },
        |result| Msg::Files(FilesMsg::DebugInstallDone(result)),
    )
}
