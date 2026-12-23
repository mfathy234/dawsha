//! Services command actions for the window.

use super::*;
use crate::services_pages::picked_packages;
use crate::services_ui_runtime::Runtime;
use dawsha_services::run_commands::RunCommand;
/// Which command action a button asked for.
#[derive(Clone, Copy)]
pub(super) enum Action {
    Start,
    Restart,
}

pub(super) fn command_action(app: &mut App, id: String, action: Action) -> Task<Msg> {
    let Some(found) = app.services.discovered.as_ref() else {
        return Task::none();
    };
    let Some(command) = found.commands.iter().find(|c| c.id == id).cloned() else {
        return Task::none();
    };
    let folder = found.folder.clone();
    let selection = found.selection_id.clone();
    app.services.busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    crate::work::perform(
        async move { run_command(&runtime, &folder, &selection, &command, action) },
        |result| wrap(ServicesMsg::Done(result)),
    )
}

fn run_command(
    runtime: &Runtime,
    folder: &str,
    selection: &str,
    command: &RunCommand,
    action: Action,
) -> Result<String, String> {
    match action {
        Action::Start => runtime
            .start(folder, selection, command)
            .map(|run| format!("Started {}.", run.name))
            .map_err(|error| error.message().to_string()),
        Action::Restart => runtime
            .restart(folder, selection, command)
            .map(|run| format!("Restarted {}.", run.name))
            .map_err(|error| error.message().to_string()),
    }
}

/// Stops a run now: a stop is not asked for, as in the Electron window.
pub(super) fn stop_run(app: &mut App, id: String) -> Task<Msg> {
    let name = app
        .services
        .runs
        .iter()
        .find(|run| run.id == id)
        .map(|run| run.name.clone())
        .unwrap_or_default();
    app.services.busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    crate::work::perform(
        async move {
            runtime
                .stop(&id)
                .map(|()| format!("Stopping {name}."))
                .map_err(|error| error.message().to_string())
        },
        |result| wrap(ServicesMsg::Done(result)),
    )
}

pub(super) fn check_packages(app: &mut App) -> Task<Msg> {
    let Some((folder, project_id)) = app.services.discovered.as_ref().and_then(|found| {
        found
            .projects
            .first()
            .map(|project| (found.folder.clone(), project.id.clone()))
    }) else {
        return Task::none();
    };
    if app.services.deps_busy {
        return Task::none();
    }
    app.services.deps_busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    crate::work::perform(
        async move { runtime.check(&folder, &project_id) },
        |result| wrap(ServicesMsg::Checked(result)),
    )
}

pub(super) fn ask_update(app: &mut App) -> Task<Msg> {
    let project = app
        .services
        .discovered
        .as_ref()
        .and_then(|found| found.projects.first().cloned());
    let all = app
        .services
        .deps
        .as_ref()
        .map(|c| c.packages.clone())
        .unwrap_or_default();
    let chosen = picked_packages(&all, &app.services.picked);
    if chosen.is_empty() {
        notice(app, "Pick at least one package to update.", true);
        return Task::none();
    }
    match project.and_then(|project| ui::update_ask(&project, &chosen)) {
        Some(ask) => app.services.ask = Some(ask),
        None => notice(app, "Nothing to update.", false),
    }
    Task::none()
}

/// Runs the action the person confirmed; the confirmation is taken away before anything runs.
pub(super) fn confirm(app: &mut App) -> Task<Msg> {
    let Some(ask) = app.services.ask.take() else {
        return Task::none();
    };
    if let Ask::RemoveLocal { id, .. } = &ask {
        return pages::remove_local(app, id);
    }
    let Some(folder) = app
        .services
        .discovered
        .as_ref()
        .map(|found| found.folder.clone())
    else {
        return Task::none();
    };
    app.services.busy = true;
    let runtime = Arc::clone(&app.services.runtime);
    let work = async move {
        match ask {
            Ask::StopPort {
                target, name, port, ..
            } => runtime
                .free_port(target)
                .map(|()| format!("Stopped {name} on :{port}.")),
            Ask::UpdatePackages {
                project_id,
                packages,
                ..
            } => runtime
                .update(&folder, &project_id, &packages)
                .map(|_| UPDATED.to_string()),
            Ask::RemoveLocal { .. } => Err("Nothing was removed.".to_string()),
        }
    };
    crate::work::perform(work, |result| wrap(ServicesMsg::Done(result)))
}
