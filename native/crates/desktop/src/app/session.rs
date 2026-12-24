//! The Session tab's messages: reading the focused pane's session log and the files it wrote. The read runs off the window's
//! thread, and a read that is still running is not started again.

use super::{App, Msg};
use crate::chat_files::{FileTree, InventoryRead};
use crate::pane::{Kind, Pane};
use crate::panel::PanelOf;
use crate::session_outputs::SessionOutput;
use crate::session_service::load_outputs;
use crate::sessions_prefs::SideTab;
use dawsha_agents::inventory::ChatInventory;
use dawsha_agents::worker_logs::WorkerRow;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use iced::Task;
use std::time::Instant;

/// Reads the focused pane's session log, unless a read is already running.
pub(super) fn session_read(app: &mut App) -> Task<Msg> {
    if app.panel.session.loading {
        return Task::none();
    }
    app.panel.session.loading = true;
    let homes = app.locations.sessions.clone();
    let request = focused_request(app);
    let of = shown_in_panel(app);
    crate::work::perform(
        async move { load_outputs(homes.as_ref(), request) },
        move |result| Msg::SessionLoaded(of.clone(), result),
    )
}

/// The pane and agent session the panel tells about: the focused one's.
fn shown_in_panel(app: &App) -> Option<PanelOf> {
    let pane = app.panes.get(app.focused)?;
    Some((pane.snapshot.session, pane.agent_session.clone()))
}

/// However the focus moved, or when a pane turns out to run another session, what the panel showed of the last one goes.
pub(super) fn follow_focus(app: &mut App) -> Task<Msg> {
    let now = shown_in_panel(app);
    if app.panel.session.of == now {
        return Task::none();
    }
    let first = app.panel.session.of.is_none();
    let state = &mut app.panel.session;
    let other_pane = state.of.as_ref().map(|of| of.0) != now.as_ref().map(|of| of.0);
    state.of = now;
    if first {
        return Task::none();
    }
    state.outputs.clear();
    state.loaded = false;
    state.loading = false;
    state.loaded_at = None;
    state.error = None;
    state.menu = None;
    state.workers.clear();
    state.workers_loaded_at = None;
    state.workers_error = None;
    state.open_worker = None;
    state.inventory = ChatInventory::default();
    state.file_tree = FileTree::default();
    state.inventory_loaded_at = None;
    state.inventory_error = None;
    if other_pane {
        state.ui.leave_session();
    }
    super::panel::invalidate_hidden_reads(app);
    match app.side_tab_on_screen() {
        Some(tab @ (SideTab::Session | SideTab::InChat)) => super::sessions::read_side(app, tab),
        _ => Task::none(),
    }
}

/// The read finished: the files the session wrote, or why the log could not be read.
pub(super) fn session_loaded(
    app: &mut App,
    of: Option<&PanelOf>,
    result: Result<Vec<SessionOutput>, String>,
) {
    if of != shown_in_panel(app).as_ref() {
        return;
    }
    let state = &mut app.panel.session;
    state.loading = false;
    state.loaded = true;
    state.loaded_at = Some(Instant::now());
    match result {
        Ok(outputs) => {
            state.outputs = outputs;
            state.error = None;
        }
        Err(error) => state.error = Some(error),
    }
}

/// Reads cross-agent workers in a blocking worker task, only for the visible In this chat tab.
pub(super) fn workers_read(app: &mut App) -> Task<Msg> {
    if !app.panel.chat_shown() || app.panel.session.workers_loading {
        return Task::none();
    }
    app.panel.session.workers_loading = true;
    app.panel.session.workers_generation = app.panel.session.workers_generation.wrapping_add(1);
    let generation = app.panel.session.workers_generation;
    let homes = app.locations.sessions.clone();
    let reader = app.panel.session.reader.clone();
    let data_dir = dawsha_supervisor::paths::data_dir();
    let request = app.panes.get(app.focused).and_then(request_for);
    let Some(request) = request else {
        app.panel.session.workers_loading = false;
        app.panel.session.workers_loaded_at = Some(Instant::now());
        app.panel.session.workers.clear();
        return Task::none();
    };
    let agent = crate::chat_log::agent_name(request.agent).to_string();
    let session_id = request.session_id.unwrap_or_default();
    let folder = request.folder;
    crate::work::perform(
        async move {
            let work_agent = agent.clone();
            let work_id = session_id.clone();
            let work_folder = folder.clone();
            let result = tokio::task::spawn_blocking(move || {
                let Some(homes) = homes else {
                    return Ok(Vec::new());
                };
                reader
                    .lock()
                    .map_err(|_| "The session reader is unavailable.".to_string())?
                    .workers(
                        &homes,
                        &data_dir,
                        &work_agent,
                        &work_id,
                        &work_folder,
                        Instant::now(),
                    )
            })
            .await
            .map_err(|_| "The worker scan could not finish.".to_string())
            .and_then(|result| result);
            (generation, agent, session_id, folder, result)
        },
        |(generation, agent, session_id, folder, result)| Msg::WorkersLoaded {
            generation,
            agent,
            session_id,
            folder,
            result,
        },
    )
}

/// Applies worker rows only when the request generation and focused session still match.
pub(super) fn workers_loaded(
    app: &mut App,
    generation: u64,
    agent: &str,
    session_id: &str,
    folder: &str,
    result: Result<Vec<WorkerRow>, String>,
) {
    let shown = app.panel.chat_shown();
    let state = &mut app.panel.session;
    if generation != state.workers_generation {
        return;
    }
    state.workers_loading = false;
    if !shown {
        return;
    }
    let current = app.panes.get(app.focused).and_then(request_for);
    let matches_request = current.as_ref().is_some_and(|request| {
        crate::chat_log::agent_name(request.agent) == agent
            && request.session_id.as_deref() == Some(session_id)
            && request.folder == folder
    });
    if !matches_request {
        return;
    }
    state.workers_loaded_at = Some(Instant::now());
    match result {
        Ok(workers) => {
            state.workers = workers;
            state.workers_error = None;
        }
        Err(error) => state.workers_error = Some(error),
    }
}

/// Reads the focused transcript inventory while In this chat is visible.
pub(super) fn inventory_read(app: &mut App) -> Task<Msg> {
    if !app.panel.chat_shown() || app.panel.session.inventory_loading {
        return Task::none();
    }
    app.panel.session.inventory_loading = true;
    app.panel.session.inventory_generation = app.panel.session.inventory_generation.wrapping_add(1);
    let generation = app.panel.session.inventory_generation;
    let homes = app.locations.sessions.clone();
    let reader = app.panel.session.reader.clone();
    let spent = app.panel.session.spent.take();
    let request = app.panes.get(app.focused).and_then(request_for);
    let Some(request) = request else {
        app.panel.session.inventory_loading = false;
        app.panel.session.inventory_loaded_at = Some(Instant::now());
        app.panel.session.inventory = ChatInventory::default();
        app.panel.session.file_tree = FileTree::default();
        app.panel.session.ui.forget();
        return Task::none();
    };
    let agent = crate::chat_log::agent_name(request.agent).to_string();
    let session_id = request.session_id.unwrap_or_default();
    let folder = request.folder;
    crate::work::perform(
        async move {
            let work_agent = agent.clone();
            let work_id = session_id.clone();
            let work_folder = folder.clone();
            let result = tokio::task::spawn_blocking(move || {
                // Freeing a long session's last read takes milliseconds: done here.
                drop(spent);
                let Some(homes) = homes else {
                    return Ok(InventoryRead::default());
                };
                let inventory = reader
                    .lock()
                    .map_err(|_| "The session reader is unavailable.".to_string())?
                    .inventory(&homes, &work_agent, &work_id, &work_folder, Instant::now())?;
                // The tree and the marks grow with the session: made here, not by the window.
                Ok(InventoryRead::new(inventory, &work_folder))
            })
            .await
            .map_err(|_| "The inventory read could not finish.".to_string())
            .and_then(|result| result);
            (generation, agent, session_id, folder, result)
        },
        |(generation, agent, session_id, folder, result)| Msg::InventoryLoaded {
            generation,
            agent,
            session_id,
            folder,
            result,
        },
    )
}

/// Applies inventory only when its request still names the visible focused session.
pub(super) fn inventory_loaded(
    app: &mut App,
    generation: u64,
    agent: &str,
    session_id: &str,
    folder: &str,
    result: Result<InventoryRead, String>,
) {
    let shown = app.panel.chat_shown();
    let state = &mut app.panel.session;
    if generation != state.inventory_generation {
        return;
    }
    state.inventory_loading = false;
    if !shown {
        return;
    }
    let current = app.panes.get(app.focused).and_then(request_for);
    let matches_request = current.as_ref().is_some_and(|request| {
        crate::chat_log::agent_name(request.agent) == agent
            && request.session_id.as_deref() == Some(session_id)
            && request.folder == folder
    });
    if !matches_request {
        return;
    }
    state.inventory_loaded_at = Some(Instant::now());
    match result {
        Ok(read) => {
            let marks = state.ui.observe(read.marks);
            let inventory = std::mem::replace(&mut state.inventory, read.inventory);
            let tree = std::mem::replace(&mut state.file_tree, read.tree);
            state.spent = Some(Box::new(InventoryRead {
                inventory,
                tree,
                marks,
            }));
            state.inventory_error = None;
        }
        Err(error) => state.inventory_error = Some(error),
    }
}

/// The log the focused pane's agent session is written to: the session the pane was matched to, in the folder it started in.
/// A shell, or a pane not matched yet, has no log, so the tab lists nothing for it.
fn focused_request(app: &App) -> Option<LogRequest> {
    request_for(app.panes.get(app.focused)?)
}

/// The log request of one pane, as [`focused_request`] builds it; the Chat view reads the same logs.
pub(super) fn request_for(pane: &Pane) -> Option<LogRequest> {
    let agent = match pane.kind {
        Kind::Shell => return None,
        Kind::Claude => LogAgent::Claude,
        Kind::Codex => LogAgent::Codex,
        Kind::Antigravity => LogAgent::Agy,
    };
    Some(LogRequest {
        agent,
        session_id: Some(pane.agent_session.clone()?),
        folder: pane.launch.as_ref()?.cwd.clone(),
        version: None,
    })
}
