//! Automatic layout snapshots and named layouts: saving them off the window's thread, the dialogs that ask
//! before anything is opened or deleted, and starting what a layout names. Nothing here ends a session.

use super::launch::spawn_launcher;
use super::layout_snapshots::{listed, now_millis, read_list, set_aside_note, snapshot_name};
use super::{App, Msg, LAUNCHERS};
use crate::layouts::{self, Checked, Open, Shown};
use crate::pane::Pane;
use dawsha_store::layout_snapshots::{LayoutSnapshot, LayoutSnapshotStore};
use iced::Task;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

const REPORTED: usize = 4;

/// The name field of the save and rename dialog.
pub const NAME_ID: &str = "layout-name";

/// What the window keeps for layouts.
#[derive(Debug, Default)]
pub struct LayoutsState {
    /// The snapshot file's store. Only the real window sets it, so a test never writes the real file.
    pub store: Option<Arc<Mutex<LayoutSnapshotStore>>>,
    /// The dialog that is open.
    pub dialog: Option<Dialog>,
    pub(super) next_capture: Option<Instant>,
    capture_failed: bool,
    pub(super) list_request: u64,
    open_request: u64,
}

/// The layout dialogs.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// "Restore an earlier layout": the snapshots, newest first.
    Earlier(Vec<LayoutSnapshot>),
    /// Restore this snapshot?
    Restore(LayoutSnapshot),
    /// Open this saved layout beside the running sessions?
    Open(String),
    /// The name of a new layout, or of the one being renamed.
    Name {
        /// The layout being renamed; None while saving a new one.
        target: Option<String>,
        /// The name typed.
        name: String,
        /// Why it cannot be used.
        error: Option<String>,
        /// The panes a new layout will hold.
        workspace: Value,
    },
    /// Delete this saved layout?
    Delete(String),
}

/// Messages of layouts and snapshots.
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutMsg {
    /// An automatic snapshot finished: where a damaged file was kept, or why it was not saved.
    Captured(Result<Option<PathBuf>, String>),
    /// Turn automatic snapshots on or off.
    Snapshots(bool),
    /// Open "Restore an earlier layout".
    RestoreEarlier,
    /// The snapshots were read.
    Listed(u64, Result<(Vec<LayoutSnapshot>, Option<PathBuf>), String>),
    /// A snapshot was picked from the list.
    Pick(usize),
    /// The restore or open question was answered yes.
    Confirm,
    /// Close the dialog, changing nothing.
    Close,
    /// The folders of a layout were looked at.
    Checked(u64, String, Vec<Checked>),
    /// Save the open panes as a named layout.
    Save,
    /// The layout name was edited.
    Name(String),
    /// Save or rename with the typed name.
    SubmitName,
    /// Open a saved layout.
    Open(String),
    /// Rename a saved layout.
    Rename(String),
    /// Ask to delete a saved layout.
    AskDelete(String),
    /// Delete it.
    Delete,
}

fn folder_of(pane: &Pane) -> String {
    pane.launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .filter(|cwd| !cwd.is_empty())
        .or_else(|| pane.folder.clone())
        .unwrap_or_default()
}

fn running(app: &App) -> impl Iterator<Item = (usize, &Pane)> {
    app.panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| !pane.ended())
}

/// The workspace of the running panes.
pub(super) fn current(app: &App, portable: bool) -> Value {
    let shown: Vec<Shown> = running(app)
        .map(|(i, pane)| Shown {
            folder: folder_of(pane),
            agent: pane.kind,
            session: pane.agent_session.clone(),
            name: pane.name.clone(),
            focused: i == app.focused,
            pane: super::tabs::group_of(pane).0,
            front: !pane.behind,
        })
        .collect();
    layouts::workspace(
        &shown,
        &app.settings.sidebar.projects,
        app.settings.font_size,
        portable,
    )
}

fn saved<'a>(app: &'a App, id: &str) -> Option<&'a Value> {
    app.settings
        .layouts
        .iter()
        .find(|layout| layouts::id(layout) == id)
}

/// Looks at the layout's folders off the window's thread, then starts it.
fn start(app: &mut App, title: String, workspace: &Value) -> Task<Msg> {
    app.layouts.dialog = None;
    app.layouts.open_request += 1;
    let request = app.layouts.open_request;
    let entries = layouts::entries(workspace);
    let projects = app.settings.sidebar.projects.clone();
    crate::work::perform(
        async move { layouts::check(&entries, &projects) },
        move |checked| Msg::Layouts(LayoutMsg::Checked(request, title.clone(), checked)),
    )
}

fn report(title: &str, total: usize, plan: &layouts::Plan) -> String {
    if total == 0 {
        return format!("“{title}” has no session to open.");
    }
    let opened = plan.start.len();
    if plan.skipped.is_empty() {
        let word = if total == 1 { "session" } else { "sessions" };
        return format!("Opened “{title}” ({total} {word}).");
    }
    let mut why = plan
        .skipped
        .iter()
        .take(REPORTED)
        .cloned()
        .collect::<Vec<_>>();
    if plan.skipped.len() > REPORTED {
        why.push(format!("and {} more", plan.skipped.len() - REPORTED));
    }
    format!(
        "Opened “{title}” ({opened} of {total} sessions). Not opened: {}.",
        why.join("; ")
    )
}

fn checked(app: &mut App, title: &str, checked: &[Checked]) -> Task<Msg> {
    let open: Vec<Open> = running(app)
        .map(|(_, pane)| Open {
            folder: folder_of(pane),
            agent: pane.kind,
            session: pane.agent_session.clone(),
            command: app
                .commands
                .get(&pane.snapshot.session)
                .cloned()
                .unwrap_or_default(),
        })
        .collect();
    let plan = layouts::plan(checked, &open);
    let shown = if plan.start.is_empty() {
        Task::none()
    } else {
        app.show_settings = false;
        app.sessions.layouts_open = false;
        super::update(app, Msg::Sessions(super::sessions::SessionsMsg::Open))
    };
    let batch = super::tabs::batch(app);
    for (order, start) in plan.start.iter().enumerate() {
        if let Some(index) = LAUNCHERS.iter().position(|(k, _, _)| *k == start.agent) {
            let (args, folder) = (start.args.clone(), start.folder.clone());
            match start.tab {
                Some((place, front)) => {
                    let tab = (batch + place as u64, order, front);
                    super::tabs::start_tab(app, index, args, folder, tab);
                }
                None => {
                    spawn_launcher(app, index, args, folder);
                }
            }
        }
    }
    app.status = report(title, checked.len(), &plan);
    shown
}

fn ask_name(app: &mut App, target: Option<String>, name: String, workspace: Value) -> Task<Msg> {
    app.sessions.layouts_open = false;
    app.layouts.dialog = Some(Dialog::Name {
        target,
        name,
        error: None,
        workspace,
    });
    iced::widget::operation::focus(NAME_ID)
}

fn submit_name(app: &mut App) {
    let Some(Dialog::Name {
        target,
        name,
        workspace,
        ..
    }) = app.layouts.dialog.clone()
    else {
        return;
    };
    if let Some(why) = layouts::name_error(&name, &app.settings.layouts, target.as_deref()) {
        if let Some(Dialog::Name { error, .. }) = app.layouts.dialog.as_mut() {
            *error = Some(why);
        }
        return;
    }
    let name = name.trim().to_string();
    app.layouts.dialog = None;
    super::change_settings(app, |settings| {
        if let Some(id) = &target {
            if let Some(layout) = settings.layouts.iter_mut().find(|l| layouts::id(l) == id) {
                layout["name"] = json!(name);
            }
            return;
        }
        let mut layout = workspace.clone();
        let created = now_millis();
        let mut id = format!("layout-{created}");
        while settings.layouts.iter().any(|l| layouts::id(l) == id) {
            id.push('-');
        }
        layout["id"] = json!(id);
        layout["name"] = json!(name);
        layout["createdAt"] = json!(created);
        settings.layouts.push(layout);
    });
}

/// Handles one message of layouts and snapshots.
pub(super) fn update(app: &mut App, message: LayoutMsg) -> Task<Msg> {
    match message {
        LayoutMsg::Captured(Ok(Some(kept))) => app.status = set_aside_note(&kept),
        LayoutMsg::Captured(Ok(None)) => app.layouts.capture_failed = false,
        LayoutMsg::Captured(Err(error)) => {
            // Said once until a save works again, not every minute.
            if !std::mem::replace(&mut app.layouts.capture_failed, true) {
                app.status = format!("Could not save a layout snapshot: {error}");
            }
        }
        LayoutMsg::Snapshots(on) => {
            super::change_settings(app, |s| s.agent_status.layout_snapshots = on);
        }
        LayoutMsg::RestoreEarlier => return read_list(app),
        LayoutMsg::Listed(request, result) => {
            if request == app.layouts.list_request {
                listed(app, result);
            }
        }
        LayoutMsg::Pick(index) => {
            if let Some(Dialog::Earlier(list)) = &app.layouts.dialog {
                if let Some(snapshot) = list.get(index).cloned() {
                    app.layouts.dialog = Some(Dialog::Restore(snapshot));
                }
            }
        }
        LayoutMsg::Confirm => match app.layouts.dialog.clone() {
            Some(Dialog::Restore(snapshot)) => {
                let title = snapshot_name(snapshot.at);
                return start(app, title, &snapshot.workspace);
            }
            Some(Dialog::Open(id)) => {
                if let Some(layout) = saved(app, &id).cloned() {
                    return start(app, layouts::name(&layout).to_string(), &layout);
                }
                app.layouts.dialog = None;
            }
            _ => {}
        },
        LayoutMsg::Close => {
            app.layouts.dialog = None;
            app.layouts.list_request += 1;
        }
        LayoutMsg::Checked(request, title, found) => {
            if request == app.layouts.open_request {
                return checked(app, &title, &found);
            }
        }
        LayoutMsg::Save => {
            let workspace = current(app, true);
            if layouts::pane_count(&workspace) == 0 {
                app.status =
                    "Open a session in a saved project first, then save the layout.".into();
            } else {
                return ask_name(app, None, String::new(), workspace);
            }
        }
        LayoutMsg::Name(text) => {
            if let Some(Dialog::Name { name, error, .. }) = app.layouts.dialog.as_mut() {
                *name = text;
                *error = None;
            }
        }
        LayoutMsg::SubmitName => submit_name(app),
        LayoutMsg::Open(id) => {
            let Some(layout) = saved(app, &id).cloned() else {
                return Task::none();
            };
            app.sessions.layouts_open = false;
            if running(app).next().is_some() {
                app.layouts.dialog = Some(Dialog::Open(id));
            } else {
                return start(app, layouts::name(&layout).to_string(), &layout);
            }
        }
        LayoutMsg::Rename(id) => {
            if let Some(name) = saved(app, &id).map(|l| layouts::name(l).to_string()) {
                return ask_name(app, Some(id), name, Value::Null);
            }
        }
        LayoutMsg::AskDelete(id) => {
            if saved(app, &id).is_some() {
                app.sessions.layouts_open = false;
                app.layouts.dialog = Some(Dialog::Delete(id));
            }
        }
        LayoutMsg::Delete => {
            if let Some(Dialog::Delete(id)) = app.layouts.dialog.take() {
                super::change_settings(app, |settings| {
                    settings.layouts.retain(|l| layouts::id(l) != id);
                });
            }
        }
    }
    Task::none()
}
