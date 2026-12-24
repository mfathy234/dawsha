//! The MCP section of Settings' messages: reading the servers and their status, the Add and Edit form, switches, Reveal, and
//! Remove (which waits for confirmation). The file work runs off the window's thread; one read or change runs at a time.

use super::{App, Msg};
use crate::mcp_form::{edit_form, new_form, FormEdit, McpForm};
use crate::mcp_service::{
    add_mcp, edit_mcp, load_mcp, load_status, open_mcp_config_with, read_for_edit, remove_mcp,
    reveal_mcp, toggle_mcp, EditTarget, McpLocations, McpSnapshot, Projects,
};
use crate::panel::McpRemove;
use dawsha_mcp::McpStatusReport;
use iced::Task;
use std::path::PathBuf;

/// The locations and projects a busy-guarded action needs.
type Start = (Option<McpLocations>, Projects);

/// The recent folders as the MCP section reads them: each with the name it is listed under (its last folder name).
pub(crate) fn projects_of(app: &App) -> Projects {
    app.settings
        .recent_folders
        .iter()
        .map(|folder| {
            let path = PathBuf::from(folder);
            let name = path.file_name().map_or_else(
                || folder.clone(),
                |name| name.to_string_lossy().into_owned(),
            );
            (name, path)
        })
        .collect()
}

/// Marks the MCP section busy and returns what the work needs, or None while another read or change is running.
fn begin(app: &mut App) -> Option<Start> {
    if app.panel.mcp.busy {
        return None;
    }
    app.panel.mcp.busy = true;
    app.panel.mcp.error = None;
    Some((app.locations.mcp.clone(), projects_of(app)))
}

/// Lists the servers the first time Settings opens; later opens keep the list until Refresh.
pub(super) fn mcp_show(app: &mut App) -> Task<Msg> {
    if app.panel.mcp.snapshot.is_some() {
        return Task::none();
    }
    mcp_read(app)
}

/// Lists the servers again and then checks their status.
pub(super) fn mcp_read(app: &mut App) -> Task<Msg> {
    let Some((locations, projects)) = begin(app) else {
        return Task::none();
    };
    crate::work::perform(
        async move { load_mcp(locations.as_ref(), &projects) },
        Msg::McpLoaded,
    )
}

/// The list finished: it is shown, and Claude's status is checked next.
pub(super) fn mcp_loaded(app: &mut App, result: Result<McpSnapshot, String>) -> Task<Msg> {
    app.panel.mcp.busy = false;
    match result {
        Ok(snapshot) => {
            app.panel.mcp.snapshot = Some(snapshot);
            app.panel.mcp.error = None;
            status_task(app)
        }
        Err(error) => {
            app.panel.mcp.error = Some(error);
            Task::none()
        }
    }
}

pub(super) fn status_task(app: &mut App) -> Task<Msg> {
    let Some(snapshot) = &app.panel.mcp.snapshot else {
        return Task::none();
    };
    let servers: Vec<_> = snapshot.rows.iter().map(|row| row.server.clone()).collect();
    let locations = app.locations.mcp.clone();
    let projects = projects_of(app);
    app.panel.mcp.status_loading = true;
    crate::work::perform(
        async move { load_status(locations.as_ref(), &projects, &servers) },
        Msg::McpStatusLoaded,
    )
}

/// The status check finished.
pub(super) fn mcp_status_loaded(app: &mut App, report: McpStatusReport) {
    app.panel.mcp.status_loading = false;
    app.panel.mcp.status = Some(report);
}

/// A change to the servers finished: the list is replaced and the status is checked again.
fn apply(app: &mut App, result: Result<McpSnapshot, String>) -> Task<Msg> {
    match result {
        Ok(snapshot) => {
            app.panel.mcp.details.shown = None;
            app.panel.mcp.details.copied = None;
            app.panel.mcp.snapshot = Some(snapshot);
            app.panel.mcp.error = None;
            status_task(app)
        }
        Err(error) => {
            app.panel.mcp.error = Some(error);
            Task::none()
        }
    }
}

/// A switch, a removal or a plain change finished.
pub(super) fn mcp_changed(app: &mut App, result: Result<McpSnapshot, String>) -> Task<Msg> {
    app.panel.mcp.busy = false;
    apply(app, result)
}

/// Opens the Add form, with Claude Code and user scope ticked.
pub(super) fn open_add(app: &mut App) {
    app.panel.mcp.form = Some(new_form(projects_of(app)));
}

/// Reads one server for the Edit form; the form opens when the read finishes.
pub(super) fn request_edit(app: &mut App, id: String) -> Task<Msg> {
    let locations = app.locations.mcp.clone();
    let projects = projects_of(app);
    crate::work::perform(
        async move { read_for_edit(locations.as_ref(), &projects, &id) },
        Msg::McpEditLoaded,
    )
}

/// The server's definition was read: the Edit form opens with it.
pub(super) fn edit_loaded(app: &mut App, result: Result<EditTarget, String>) {
    match result {
        Ok(target) => app.panel.mcp.form = Some(edit_form(target, projects_of(app))),
        Err(error) => app.panel.mcp.error = Some(error),
    }
}

pub(super) fn close_form(app: &mut App) {
    app.panel.mcp.form = None;
}

/// A change typed in the form, or a chosen option.
pub(super) fn form_edit(app: &mut App, edit: FormEdit) {
    if let Some(form) = app.panel.mcp.form.as_mut() {
        form.apply(edit);
    }
}

/// Validates the form and saves it: a new server for Add, a rewrite for Edit.
pub(super) fn save_form(app: &mut App) -> Task<Msg> {
    let Some(form) = app.panel.mcp.form.as_mut() else {
        return Task::none();
    };
    if form.saving || !form.validate() {
        return Task::none();
    }
    let Some((locations, projects)) = begin(app) else {
        return Task::none();
    };
    let Some(form) = app.panel.mcp.form.as_mut() else {
        app.panel.mcp.busy = false;
        return Task::none();
    };
    form.saving = true;
    form.message = None;
    save_task(form, locations, projects)
}

fn save_task(form: &McpForm, locations: Option<McpLocations>, projects: Projects) -> Task<Msg> {
    let draft = form.draft();
    match form.editing.as_ref().map(|target| target.id.clone()) {
        Some(id) => crate::work::perform(
            async move { edit_mcp(locations.as_ref(), &projects, &id, &draft) },
            Msg::McpSaved,
        ),
        None => {
            let new = form.new_server();
            crate::work::perform(
                async move { add_mcp(locations.as_ref(), &projects, &new) },
                Msg::McpSaved,
            )
        }
    }
}

/// The form's save finished: the form closes and the list is replaced, or the form keeps the sentence.
pub(super) fn form_saved(app: &mut App, result: Result<McpSnapshot, String>) -> Task<Msg> {
    app.panel.mcp.busy = false;
    match result {
        Ok(snapshot) => {
            app.panel.mcp.form = None;
            app.panel.mcp.snapshot = Some(snapshot);
            app.panel.mcp.error = None;
            status_task(app)
        }
        Err(error) => {
            if let Some(form) = app.panel.mcp.form.as_mut() {
                form.saving = false;
                form.message = Some(error);
            } else {
                app.panel.mcp.error = Some(error);
            }
            Task::none()
        }
    }
}

/// Switches one server on or off in its own file.
pub(super) fn toggle(app: &mut App, id: String, enabled: bool) -> Task<Msg> {
    let Some((locations, projects)) = begin(app) else {
        return Task::none();
    };
    crate::work::perform(
        async move { toggle_mcp(locations.as_ref(), &projects, &id, enabled) },
        Msg::McpChanged,
    )
}

/// Opens the folder that holds the server's file.
pub(super) fn reveal(app: &mut App, id: String) -> Task<Msg> {
    let locations = app.locations.mcp.clone();
    let projects = projects_of(app);
    crate::work::perform(
        async move { reveal_mcp(locations.as_ref(), &projects, &id) },
        Msg::McpRevealed,
    )
}

pub(super) fn revealed(app: &mut App, result: Result<(), String>) {
    if let Err(error) = result {
        app.panel.mcp.error = Some(error);
    }
}

/// Opens the selected server's config file with its default application.
pub(super) fn open_config(app: &App, id: String) -> Task<Msg> {
    let locations = app.locations.mcp.clone();
    let projects = projects_of(app);
    let launcher = app.file_launcher.clone();
    crate::work::perform(
        async move { open_mcp_config_with(launcher.as_ref(), locations.as_ref(), &projects, &id) },
        Msg::McpConfigOpened,
    )
}

/// Asks the user to confirm removing a server; nothing changes until they confirm.
pub(super) fn ask_remove(app: &mut App, id: String) {
    let Some(snapshot) = &app.panel.mcp.snapshot else {
        return;
    };
    let Some(row) = snapshot.rows.iter().find(|row| row.server.id == id) else {
        return;
    };
    let agent = if row.server.agent == "codex" {
        "Codex"
    } else {
        "Claude Code"
    };
    app.panel.mcp.confirm_remove = Some(McpRemove {
        id,
        name: row.server.name.clone(),
        place: format!(
            "{agent} ({}, {})",
            row.server.scope,
            row.server.file.display()
        ),
    });
}

pub(super) fn cancel_remove(app: &mut App) {
    app.panel.mcp.confirm_remove = None;
}

/// Runs the confirmed removal. While another action runs the question stays open, so it can be confirmed then.
pub(super) fn confirm_remove(app: &mut App) -> Task<Msg> {
    if app.panel.mcp.busy {
        return Task::none();
    }
    let Some(remove) = app.panel.mcp.confirm_remove.take() else {
        return Task::none();
    };
    let Some((locations, projects)) = begin(app) else {
        app.panel.mcp.confirm_remove = Some(remove);
        return Task::none();
    };
    crate::work::perform(
        async move { remove_mcp(locations.as_ref(), &projects, &remove.id) },
        Msg::McpChanged,
    )
}
