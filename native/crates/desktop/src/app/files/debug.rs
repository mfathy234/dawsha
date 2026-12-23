//! Project configuration and breakpoint actions for the Files Run and Debug panel.

use super::super::{App, Msg};
use crate::files_ui::FilesMsg;
use dawsha_debug::breakpoints::BreakpointStore;
use dawsha_debug::configs::{config_list, remove_config, save_config};
use dawsha_debug::model::{CustomConfigInput, SourceBreakpoint};
use iced::Task;
use std::path::PathBuf;
use std::sync::Arc;

fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

fn breakpoint_file() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join("debug-breakpoints.json")
}

/// Reads detected configurations and saved breakpoints away from the window thread.
pub(super) fn read(folder: String, runtime: Arc<super::debug_runtime::DebugRuntime>) -> Task<Msg> {
    let key = folder.clone();
    Task::perform(
        async move {
            let selected = runtime.selected.get(&folder);
            let (configs, warnings) = config_list(&folder, selected.as_deref())
                .map_err(|error| error.to_string())
                .map(|list| (list.configs, list.warnings))?;
            let store = BreakpointStore::new(breakpoint_file());
            let saved = store.get(&folder).map_err(|error| error.to_string())?;
            Ok((
                configs,
                warnings,
                saved.files,
                saved.exceptions,
                selected,
                runtime.toolchain.all(),
            ))
        },
        move |result| wrap(FilesMsg::DebugLoaded(key.clone(), result)),
    )
}

/// Applies Run and Debug panel messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    if let Some(task) = super::debug_run::update(app, &message) {
        return Some(task);
    }
    match message {
        FilesMsg::DebugPickerToggle => {
            app.files.debug.picker_open = !app.files.debug.picker_open;
            Some(Task::none())
        }
        FilesMsg::DebugRead => Some(read_for_app(app)),
        FilesMsg::DebugLoaded(folder, result) => {
            if app.files.folder.as_deref() == Some(folder.as_str()) {
                app.files.debug.loading = false;
                match result {
                    Ok((configs, warnings, breakpoints, exceptions, selected, toolchains)) => {
                        app.files.debug.configs = configs;
                        app.files.debug.selected = selected
                            .filter(|id| app.files.debug.configs.iter().any(|item| &item.id == id))
                            .or_else(|| {
                                app.files.debug.configs.first().map(|item| item.id.clone())
                            });
                        app.files.debug.warnings = warnings;
                        app.files.debug.toolchains = toolchains;
                        app.files.debug.breakpoints = breakpoints;
                        app.files.debug.exceptions = if exceptions.is_empty() {
                            dawsha_debug::model::default_exception_filters()
                        } else {
                            exceptions
                        };
                        app.files.debug.error = None;
                    }
                    Err(error) => app.files.debug.error = Some(error),
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugSelect(id) => {
            let Some(folder) = app.files.folder.clone() else {
                return Some(Task::none());
            };
            app.files.debug.selected = Some(id.clone());
            app.files.debug.picker_open = false;
            let runtime = super::debug_runtime::DebugRuntime::for_app(app);
            let result_folder = folder.clone();
            Some(Task::perform(
                async move {
                    runtime.selected.set(&folder, &id);
                    runtime.selected.flush().map_err(|error| {
                        format!("Could not remember the selected configuration: {error}")
                    })
                },
                move |result| wrap(FilesMsg::DebugSelected(result_folder, result)),
            ))
        }
        FilesMsg::DebugSelected(folder, result) => {
            if app.files.folder.as_deref() == Some(folder.as_str()) {
                if let Err(error) = result {
                    app.files.debug.error = Some(error);
                }
            }
            Some(Task::none())
        }
        FilesMsg::DebugAdd => {
            let state = &mut app.files.debug;
            state.editing = None;
            state.config_name.clear();
            state.config_command.clear();
            state.config_args.clear();
            state.config_cwd = ".".to_string();
            state.error = None;
            Some(Task::none())
        }
        FilesMsg::DebugEdit => {
            let state = &mut app.files.debug;
            if let Some(config) = state
                .configs
                .iter()
                .find(|item| Some(&item.id) == state.selected.as_ref())
            {
                state.editing = Some(config.id.clone());
                state.config_name = config.name.clone();
                state.config_command = config.command.clone();
                state.config_args = config.args.clone();
                state.config_cwd = config.cwd.clone();
                state.error = None;
            }
            Some(Task::none())
        }
        FilesMsg::DebugAskRemove(id) => {
            if let Some(config) = app
                .files
                .debug
                .configs
                .iter()
                .find(|item| item.id == id && item.custom)
            {
                app.files.debug.removing = Some((config.id.clone(), config.name.clone()));
            }
            Some(Task::none())
        }
        FilesMsg::DebugCancelRemove => {
            app.files.debug.removing = None;
            Some(Task::none())
        }
        FilesMsg::DebugConfirmRemove => {
            let removing = app.files.debug.removing.take();
            let Some(folder) = app.files.folder.clone() else {
                return Some(Task::none());
            };
            let Some((id, _)) = removing else {
                return Some(Task::none());
            };
            let key = folder.clone();
            Some(Task::perform(
                async move { remove_config(&folder, &id).map_err(|e| e.to_string()) },
                move |result| wrap(FilesMsg::DebugChanged(key.clone(), result)),
            ))
        }
        FilesMsg::DebugConfigField(key, value) => {
            let state = &mut app.files.debug;
            match key {
                "name" => state.config_name = value,
                "command" => state.config_command = value,
                "args" => state.config_args = value,
                "cwd" => state.config_cwd = value,
                "cancel" => {
                    state.editing = None;
                    state.config_name.clear();
                    state.error = None;
                }
                _ => {}
            }
            Some(Task::none())
        }
        FilesMsg::DebugSave => Some(save(app)),
        FilesMsg::DebugToggleBreakpoint(file, line) => Some(toggle_breakpoint(app, file, line)),
        FilesMsg::DebugRemoveBreakpoint(file, line) => Some(remove_breakpoint(app, file, line)),
        FilesMsg::DebugChanged(folder, result) => {
            if folder.is_empty() {
                if let Err(error) = result {
                    app.files.debug.error = Some(error);
                }
                return Some(Task::none());
            }
            if app.files.folder.as_deref() == Some(folder.as_str()) {
                if let Err(error) = result {
                    app.files.debug.error = Some(error);
                } else {
                    return Some(read_for_app(app));
                }
            }
            Some(Task::none())
        }
        _ => None,
    }
}

fn read_for_app(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.debug.loading = true;
    let runtime = super::debug_runtime::DebugRuntime::for_app(app);
    read(folder, runtime)
}

fn save(app: &mut App) -> Task<Msg> {
    let state = &app.files.debug;
    if state.config_name.trim().is_empty() || state.config_command.trim().is_empty() {
        app.files.debug.error = Some("Give it a name and a command.".to_string());
        return Task::none();
    }
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let input = CustomConfigInput {
        id: state.editing.clone(),
        name: state.config_name.trim().to_string(),
        command: state.config_command.trim().to_string(),
        args: state.config_args.trim().to_string(),
        cwd: if state.config_cwd.trim().is_empty() {
            ".".to_string()
        } else {
            state.config_cwd.trim().to_string()
        },
        env: Vec::new(),
        url: None,
    };
    let key = folder.clone();
    Task::perform(
        async move {
            save_config(&folder, &input)
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        move |result| wrap(FilesMsg::DebugChanged(key.clone(), result)),
    )
}

fn write_breakpoints(folder: String, file: String, items: Vec<SourceBreakpoint>) -> Task<Msg> {
    let key = folder.clone();
    Task::perform(
        async move {
            let store = BreakpointStore::new(breakpoint_file());
            store.set_file(&folder, &file, items)?;
            store.flush();
            Ok(())
        },
        move |result: Result<(), dawsha_debug::ServiceError>| {
            wrap(FilesMsg::DebugChanged(
                key.clone(),
                result.map_err(|e| e.to_string()),
            ))
        },
    )
}

fn toggle_breakpoint(app: &mut App, file: String, line: usize) -> Task<Msg> {
    let state = &mut app.files.debug;
    state.toggle_breakpoint(&file, line);
    let items = state
        .breakpoints
        .iter()
        .find(|(path, _)| path == &file)
        .map(|(_, list)| list.clone())
        .unwrap_or_default();
    app.files
        .folder
        .clone()
        .map_or_else(Task::none, |folder| write_breakpoints(folder, file, items))
}

fn remove_breakpoint(app: &mut App, file: String, line: usize) -> Task<Msg> {
    let state = &mut app.files.debug;
    let mut items = state
        .breakpoints
        .iter()
        .find(|(path, _)| path == &file)
        .map(|(_, list)| list.clone())
        .unwrap_or_default();
    items.retain(|item| item.line != line);
    state.breakpoints.retain(|(path, _)| path != &file);
    if !items.is_empty() {
        state.breakpoints.push((file.clone(), items.clone()));
    }
    app.files
        .folder
        .clone()
        .map_or_else(Task::none, |folder| write_breakpoints(folder, file, items))
}
