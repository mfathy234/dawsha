//! Paused-session controls, stack frames, scopes, variables and watch evaluation.

use super::super::super::{App, Msg};
use super::super::debug_runtime::DebugRuntime;
use crate::files_ui::FilesMsg;
use dawsha_debug::model::{DebugControl, ExceptionFilter};
use iced::Task;
use std::sync::Arc;

/// Applies a step or stop command to the current debug session.
pub(super) fn control(app: &mut App, control: DebugControl) -> Task<Msg> {
    let Some((runtime, id)) = active_session(app) else {
        return Task::none();
    };
    crate::work::perform(
        async move {
            runtime
                .sessions
                .control(&id, control)
                .map_err(|error| error.to_string())
        },
        |result| Msg::Files(FilesMsg::DebugChanged(String::new(), result)),
    )
}

/// Loads the call stack after a session pauses.
pub(super) fn load_stack(app: &mut App, id: String) -> Task<Msg> {
    let Some(runtime) = app.debug_runtime.as_ref().map(Arc::clone) else {
        return Task::none();
    };
    let key = id.clone();
    crate::work::perform(
        async move {
            runtime
                .sessions
                .stack(&id, 0)
                .map_err(|error| error.to_string())
        },
        move |result| Msg::Files(FilesMsg::DebugStackLoaded(key.clone(), result)),
    )
}

/// Selects a frame and loads its scopes.
pub(super) fn select_frame(app: &mut App, index: usize) -> Task<Msg> {
    let Some(frame) = app.files.debug.stack.get(index).cloned() else {
        return Task::none();
    };
    app.files.debug.selected_frame = Some(index);
    let Some(id) = app
        .files
        .debug
        .session
        .as_ref()
        .map(|session| session.id.clone())
    else {
        return Task::none();
    };
    load_scopes(app, id, frame.id, index)
}

pub(super) fn load_scopes(app: &mut App, id: String, frame_id: i64, index: usize) -> Task<Msg> {
    let Some(runtime) = app.debug_runtime.as_ref().map(Arc::clone) else {
        return Task::none();
    };
    let key = id.clone();
    crate::work::perform(
        async move {
            runtime
                .sessions
                .scopes(&id, frame_id)
                .map_err(|error| error.to_string())
        },
        move |result| Msg::Files(FilesMsg::DebugScopesLoaded(key.clone(), index, result)),
    )
}

/// Loads the variables of one scope.
pub(super) fn load_variables(app: &mut App, reference: i64) -> Task<Msg> {
    let Some((runtime, id)) = active_session(app) else {
        return Task::none();
    };
    let key = id.clone();
    crate::work::perform(
        async move {
            runtime
                .sessions
                .variables(&id, reference, 0)
                .map_err(|error| error.to_string())
        },
        move |result| {
            Msg::Files(FilesMsg::DebugVariablesLoaded(
                key.clone(),
                reference,
                result,
            ))
        },
    )
}

/// Expands a variable reference.
pub(super) fn expand(app: &mut App, reference: i64) -> Task<Msg> {
    let Some((runtime, id)) = active_session(app) else {
        return Task::none();
    };
    let key = id.clone();
    crate::work::perform(
        async move {
            runtime
                .sessions
                .variables(&id, reference, 0)
                .map_err(|error| error.to_string())
        },
        move |result| {
            Msg::Files(FilesMsg::DebugExpandedLoaded(
                key.clone(),
                reference,
                result,
            ))
        },
    )
}

/// Evaluates the current watch expression in the selected frame.
pub(super) fn evaluate(app: &mut App) -> Task<Msg> {
    let Some((runtime, id)) = active_session(app) else {
        return Task::none();
    };
    let Some(frame) = app
        .files
        .debug
        .selected_frame
        .and_then(|index| app.files.debug.stack.get(index))
        .map(|frame| frame.id)
    else {
        return Task::none();
    };
    let expression = app.files.debug.watch_text.clone();
    let key = id.clone();
    crate::work::perform(
        async move {
            runtime
                .sessions
                .evaluate(
                    &id,
                    Some(frame),
                    &expression,
                    dawsha_debug::protocol::EvalContext::Watch,
                )
                .map_err(|error| error.to_string())
        },
        move |result| Msg::Files(FilesMsg::DebugEvaluated(key.clone(), result)),
    )
}

fn active_session(app: &App) -> Option<(Arc<DebugRuntime>, String)> {
    Some((
        Arc::clone(app.debug_runtime.as_ref()?),
        app.files.debug.session.as_ref()?.id.clone(),
    ))
}

/// Saves exception filters and applies them to the current session when one is open.
pub(super) fn toggle_exception(app: &mut App, id: &str) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let filters = if app.files.debug.exceptions.is_empty() {
        dawsha_debug::model::default_exception_filters()
    } else {
        app.files.debug.exceptions.clone()
    };
    app.files.debug.exceptions = filters
        .iter()
        .map(|filter| ExceptionFilter {
            id: filter.id.clone(),
            label: filter.label.clone(),
            enabled: if filter.id == id {
                !filter.enabled
            } else {
                filter.enabled
            },
        })
        .collect();
    let changed = app.files.debug.exceptions.clone();
    let session_id = app
        .files
        .debug
        .session
        .as_ref()
        .map(|session| session.id.clone());
    let runtime = DebugRuntime::for_app(app);
    crate::work::perform(
        async move {
            runtime
                .sessions
                .set_exceptions(session_id.as_deref(), changed, Some(&folder))
                .map_err(|error| error.to_string())
        },
        |result| Msg::Files(FilesMsg::DebugChanged(String::new(), result)),
    )
}
