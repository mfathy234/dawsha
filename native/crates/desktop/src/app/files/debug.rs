//! Project configuration and breakpoint actions for the Files Run and Debug panel.

use super::super::{App, Msg};
use crate::files_ui::{DebugFound, FilesDebugState, FilesMsg};
use dawsha_debug::configs::{config_list, remove_config, save_config};
use dawsha_debug::model::CustomConfigInput;
use iced::Task;
use std::sync::Arc;

/// The id of the configuration picker's search box.
pub const PICKER_FIELD: &str = "files-run-config-search";

fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// Reads detected configurations and saved breakpoints away from the window thread.
pub(super) fn read(folder: String, runtime: Arc<super::debug_runtime::DebugRuntime>) -> Task<Msg> {
    let key = folder.clone();
    crate::work::perform(
        async move {
            let selected = runtime.selected.get(&folder);
            let (configs, warnings) = config_list(&folder, selected.as_deref())
                .map_err(|error| error.to_string())
                .map(|list| (list.configs, list.warnings))?;
            let saved = runtime
                .sessions
                .saved(&folder)
                .map_err(|error| error.to_string())?;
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

/// Detects the shown project's run configurations again, off the window's thread. Nothing is started.
pub(super) fn detect(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    if app.files.debug.detecting {
        app.files.debug.detect_again = true;
        return Task::none();
    }
    app.files.debug.detecting = true;
    let runtime = super::debug_runtime::DebugRuntime::for_app(app);
    let key = folder.clone();
    crate::work::perform(
        async move {
            let selected = runtime.selected.get(&folder);
            config_list(&folder, selected.as_deref())
                .map(|list| DebugFound {
                    configs: list.configs,
                    warnings: list.warnings,
                    selected: list.selected,
                })
                .map_err(|error| error.to_string())
        },
        move |result| wrap(FilesMsg::DebugDetected(key.clone(), result)),
    )
}

/// Keeps a detection's answer in its project's state; a chosen configuration that still exists stays.
fn detected(state: &mut FilesDebugState, result: Result<DebugFound, String>) {
    state.detecting = false;
    let found = match result {
        Ok(found) => found,
        Err(error) => {
            state.error = Some(error);
            return;
        }
    };
    let kept = state
        .selected
        .take()
        .filter(|id| found.configs.iter().any(|config| &config.id == id));
    state.selected = kept.or(found.selected);
    state.configs = found.configs;
    state.warnings = found.warnings;
}

fn picker_toggle(app: &mut App) -> Task<Msg> {
    app.files.debug.picker_open = !app.files.debug.picker_open;
    app.files.debug.picker_query.clear();
    if !app.files.debug.picker_open {
        return Task::none();
    }
    let focus = iced::widget::operation::focus(iced::widget::Id::new(PICKER_FIELD));
    Task::batch([detect(app), focus])
}

/// Applies Run and Debug panel messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    if let Some(task) = super::debug_run::update(app, &message) {
        return Some(task);
    }
    match message {
        FilesMsg::DebugPickerToggle => Some(picker_toggle(app)),
        FilesMsg::DebugPickerQuery(query) => {
            app.files.debug.picker_query = query;
            Some(Task::none())
        }
        FilesMsg::DebugPickerSubmit => {
            let first =
                crate::run_menu::groups(&app.files.debug.configs, &app.files.debug.picker_query)
                    .into_iter()
                    .flat_map(|group| group.items)
                    .next();
            match first {
                Some(item) => update(app, FilesMsg::DebugSelect(item.id)),
                None => Some(Task::none()),
            }
        }
        FilesMsg::DebugPickerAdd => {
            app.files.debug.picker_open = false;
            let mode = crate::files_ui::FilesMode::Debug;
            let shown = super::files_update(app, FilesMsg::SetMode(mode));
            let added = update(app, FilesMsg::DebugAdd).unwrap_or_else(Task::none);
            Some(Task::batch([shown, added]))
        }
        FilesMsg::DebugDetected(folder, result) => {
            if app.files.folder.as_deref() == Some(folder.as_str()) {
                detected(&mut app.files.debug, result);
                if std::mem::take(&mut app.files.debug.detect_again) {
                    return Some(detect(app));
                }
            } else if let Some(state) = app.files.hidden_state_mut(&folder) {
                detected(&mut state.debug, result);
                state.debug.detect_again = false;
            }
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
                        app.files.debug.asked = true;
                        app.files.debug.loaded = true;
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
            Some(crate::work::perform(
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
            state.adding = true;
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
            Some(crate::work::perform(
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
                    state.adding = false;
                    state.config_name.clear();
                    state.error = None;
                }
                _ => {}
            }
            Some(Task::none())
        }
        FilesMsg::DebugSave => Some(save(app)),
        FilesMsg::DebugToggleBreakpoint(file, line) => {
            Some(super::breakpoints::toggle(app, file, line))
        }
        FilesMsg::DebugRemoveBreakpoint(file, line) => {
            Some(super::breakpoints::remove(app, file, line))
        }
        FilesMsg::Breakpoint(message) => Some(super::breakpoints::update(app, message)),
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
                    app.files.debug.adding = false;
                    app.files.debug.editing = None;
                    app.files.debug.config_name.clear();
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
    // The form has no field for these, so an edit keeps what the configuration has.
    let edited = state
        .configs
        .iter()
        .find(|config| Some(&config.id) == state.editing.as_ref());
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
        env: edited.map(|config| config.env.clone()).unwrap_or_default(),
        url: edited.and_then(|config| config.url.clone()),
    };
    let key = folder.clone();
    crate::work::perform(
        async move {
            save_config(&folder, &input)
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        move |result| wrap(FilesMsg::DebugChanged(key.clone(), result)),
    )
}
