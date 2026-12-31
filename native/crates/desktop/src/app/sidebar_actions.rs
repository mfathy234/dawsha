//! What the sidebar's messages do to the window and the saved projects.

use super::sidebar::{projects, sessions, SidebarMsg, RENAME_ID};
use super::{App, Layout, Msg};
use crate::frame::project::Project;
use crate::sessions_prefs::SideTab;
use iced::Task;

/// Two presses on a session's row this close together rename it.
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(400);

/// Keeps a project that only its sessions showed, so it can be changed.
fn saved(app: &mut App, id: &str) {
    if app.settings.sidebar.projects.iter().any(|p| p.id == id) {
        return;
    }
    if let Some(project) = projects(app).into_iter().find(|p| p.id == id) {
        super::change_settings(app, |s| s.sidebar.projects.push(project));
    }
}

pub(super) fn find(app: &App, id: &str) -> Option<Project> {
    projects(app).into_iter().find(|p| p.id == id)
}

pub(super) fn change_project(app: &mut App, id: &str, change: impl FnOnce(&mut Project)) {
    saved(app, id);
    super::change_settings(app, |s| {
        if let Some(project) = s.sidebar.projects.iter_mut().find(|p| p.id == id) {
            change(project);
        }
    });
}

/// Makes the project's folder the one new sessions start in, with the work that follows from it;
/// None when it cannot be.
pub(super) fn use_project(app: &mut App, id: &str) -> Option<Task<Msg>> {
    let project = find(app, id)?;
    if project.folder.is_empty() {
        super::change_settings(app, |s| s.folder = None);
        return Some(Task::none());
    }
    if app.sidebar.missing.contains(&project.folder) {
        app.status = format!("The folder {} does not exist.", project.folder);
        return None;
    }
    let opened = super::folders::use_folder(app, &project.folder);
    app.settings
        .folder
        .as_deref()
        .is_some_and(|f| crate::recent::same(f, &project.folder))
        .then_some(opened)
}

fn open(app: &mut App, session: u64) -> Task<Msg> {
    let Some(i) = app
        .panes
        .iter()
        .position(|p| p.snapshot.session.0 == session)
    else {
        return Task::none();
    };
    super::recordings::leave_replay(app);
    super::orch_ui::leave(app);
    let shown = matches!(
        app.layout,
        Layout::Grid | Layout::Focus | Layout::Chat | Layout::Panel
    );
    let focus = super::update(app, Msg::Focus(i));
    if shown {
        return focus;
    }
    super::update(app, Msg::Sessions(super::sessions::SessionsMsg::Show))
}

/// Focuses a session's pane, then does `next`.
fn on_pane(app: &mut App, session: u64, next: Msg) -> Task<Msg> {
    let Some(i) = app
        .panes
        .iter()
        .position(|p| p.snapshot.session.0 == session)
    else {
        return Task::none();
    };
    let focus = super::update(app, Msg::Focus(i));
    Task::batch([focus, super::update(app, next)])
}

fn find_focus(app: &mut App) -> Task<Msg> {
    let mut tasks = Vec::new();
    // Settings hides the sidebar.
    if app.show_settings {
        super::background::close_settings(app);
    }
    if matches!(app.layout, Layout::Files | Layout::Databases) {
        let show = Msg::Sessions(super::sessions::SessionsMsg::Show);
        tasks.push(super::update(app, show));
    }
    if app.sidebar_folded() {
        app.toggle_sidebar();
        super::panes::resize_all(app);
    }
    tasks.push(iced::widget::operation::focus(crate::ui::frame::FIND_ID));
    Task::batch(tasks)
}

/// A dragged project takes the place of the one it was dropped on.
pub(super) fn reorder(app: &mut App, id: &str, target: &str) {
    saved(app, id);
    saved(app, target);
    let shown = super::sidebar_data::displayed(app);
    super::change_settings(app, |s| s.sidebar.reorder_from_display(&shown, id, target));
}

fn remove(app: &mut App) {
    let Some(id) = app.sidebar.remove.take() else {
        return;
    };
    let Some(project) = find(app, &id) else {
        return;
    };
    let ids: Vec<u64> = sessions(app)
        .iter()
        .filter(|s| s.project == id)
        .map(|s| s.id)
        .collect();
    for session in ids {
        if let Some(i) = app
            .panes
            .iter()
            .position(|p| p.snapshot.session.0 == session)
        {
            app.send(dawsha_core::message::Message::Kill {
                session: app.panes[i].snapshot.session,
            });
            super::panes::remove_pane(app, i);
        }
    }
    super::change_settings(app, |s| {
        s.sidebar.remove(&id);
        s.recent_folders = crate::recent::remove(&s.recent_folders, &project.folder);
        if s.folder
            .as_deref()
            .is_some_and(|f| crate::recent::same(f, &project.folder))
        {
            s.folder = None;
        }
    });
}

fn located(app: &mut App, id: &str, old: &str, picked: Option<String>) {
    let Some(folder) = picked.and_then(|p| crate::recent::clean(&p)) else {
        return;
    };
    // The answer of an older question: the project moved or went since.
    if find(app, id).is_none_or(|p| p.folder != old) {
        return;
    }
    change_project(app, id, |p| p.folder.clone_from(&folder));
    super::change_settings(app, |s| {
        if s.folder
            .as_deref()
            .is_some_and(|f| crate::recent::same(f, old))
        {
            s.folder = Some(folder.clone());
        }
    });
    app.sidebar.check_due = None;
}

/// Applies one message of the sidebar.
pub(super) fn update(app: &mut App, msg: SidebarMsg) -> Task<Msg> {
    if !matches!(
        msg,
        SidebarMsg::Pointer(_)
            | SidebarMsg::Menu(_)
            | SidebarMsg::Enter(_)
            | SidebarMsg::Leave(_)
            | SidebarMsg::Checked(_)
            | SidebarMsg::Located(..)
            | SidebarMsg::RenameText(_)
            | SidebarMsg::SaveRename
            | SidebarMsg::ConfirmRemove
            | SidebarMsg::Scrolled(_)
            | SidebarMsg::Broadcast(super::broadcast::BroadcastMsg::Submit(_))
    ) {
        app.sidebar.menu = None;
    }
    // A press elsewhere in the sidebar ends a rename and keeps the name, as leaving the field does.
    if !matches!(
        msg,
        SidebarMsg::Pointer(_)
            | SidebarMsg::Enter(_)
            | SidebarMsg::Leave(_)
            | SidebarMsg::Checked(_)
            | SidebarMsg::Located(..)
            | SidebarMsg::Scrolled(_)
            | SidebarMsg::Cancel
            | SidebarMsg::Care(super::care::CareMsg::RenameText(_))
            | SidebarMsg::Broadcast(super::broadcast::BroadcastMsg::Submit(_))
    ) {
        super::care::finish_rename(app, true);
    }
    match msg {
        SidebarMsg::Pointer(over) => app.sidebar.over = over,
        SidebarMsg::Filter(text) => {
            app.sidebar.filter = text;
            app.sidebar.scroll = 0.0;
        }
        SidebarMsg::Find => return find_focus(app),
        SidebarMsg::Scrolled(y) => app.sidebar.scroll = y,
        SidebarMsg::Enter(row) => app.sidebar.hover = Some(row),
        SidebarMsg::Leave(row) => {
            if app.sidebar.hover.as_ref() == Some(&row) {
                app.sidebar.hover = None;
            }
        }
        SidebarMsg::Menu(menu) => {
            let same = app
                .sidebar
                .menu
                .as_ref()
                .is_some_and(|open| open.same_target(&menu));
            app.sidebar.menu = (!same).then_some(menu);
            app.pane_menu = Default::default();
            if matches!(app.sidebar.menu, Some(super::sidebar::Menu::Pane(..))) {
                app.send(dawsha_core::message::Message::ListRecordings);
            }
        }
        SidebarMsg::Cancel => {
            app.sidebar.rename = None;
            app.sidebar.remove = None;
            app.sidebar.care.renaming = None;
            app.sidebar.care.dialog = None;
            app.sidebar.project_care.dialog = None;
            app.sidebar.broadcast.dialog = None;
            app.panel.session.ui.menu = None;
            app.panel.session.ui.next = None;
            if app.panel.usage.replace.take().is_some() {
                app.panel.usage.exporting = false;
            }
        }
        SidebarMsg::Sort(sort) => super::change_settings(app, |s| s.sidebar.sort = sort),
        SidebarMsg::HideEmpty(hide) => super::change_settings(app, |s| s.sidebar.hide_empty = hide),
        SidebarMsg::Fold(id) => super::change_settings(app, |s| s.sidebar.toggle_fold(&id)),
        SidebarMsg::FinishedFold(id) => super::change_settings(app, |s| {
            match s.sidebar.finished_open.iter().position(|open| open == &id) {
                Some(at) => {
                    s.sidebar.finished_open.remove(at);
                }
                None => s.sidebar.finished_open.push(id),
            }
        }),
        SidebarMsg::Quiet(id) => {
            if !app.sidebar.open_quiet.remove(&id) {
                app.sidebar.open_quiet.insert(id);
            }
        }
        SidebarMsg::Collapse => {
            if app.settings.appearance.framed() && app.layout == super::Layout::Files {
                app.sidebar.files_expanded = !app.sidebar.files_expanded;
            } else {
                app.toggle_sidebar();
            }
            app.sidebar.hover = None;
            super::panes::resize_all(app);
        }
        SidebarMsg::Open(session) => {
            let now = std::time::Instant::now();
            let twice = app
                .sidebar
                .pressed
                .is_some_and(|(last, at)| last == session && now.duration_since(at) < DOUBLE_CLICK);
            app.sidebar.pressed = (!twice).then_some((session, now));
            if twice {
                return super::care::update(app, super::care::CareMsg::Rename(session));
            }
            if app.show_settings {
                super::background::close_settings(app);
            }
            return open(app, session);
        }
        SidebarMsg::Care(msg) => return super::care::update(app, msg),
        SidebarMsg::Broadcast(msg) => return super::broadcast::update(app, msg),
        SidebarMsg::Project(msg) => return super::project_care::update(app, msg),
        SidebarMsg::PaneChat(session) => {
            return on_pane(app, session, Msg::SetLayout(Layout::Chat))
        }
        SidebarMsg::Maximize(session) => {
            return on_pane(app, session, Msg::SetLayout(Layout::Focus))
        }
        SidebarMsg::Restore => return super::update(app, Msg::SetLayout(Layout::Grid)),
        SidebarMsg::PaneInventory(session) => {
            let next = Msg::Sessions(super::sessions::SessionsMsg::Tab(SideTab::InChat));
            return on_pane(app, session, next);
        }
        SidebarMsg::PaneFacts(session) => {
            let notes = Msg::Sessions(super::sessions::SessionsMsg::Tab(SideTab::Notes));
            let shown = on_pane(app, session, notes);
            let facts = super::notebook::NotebookMsg::TabFacts(true);
            return Task::batch([shown, super::update(app, Msg::Notebook(facts))]);
        }
        SidebarMsg::ToggleInventory(session) => {
            let open = app.side_tab_on_screen().is_some()
                && app
                    .panes
                    .get(app.focused)
                    .is_some_and(|p| p.snapshot.session.0 == session);
            if open {
                return super::update(app, Msg::TogglePanel);
            }
            return super::update(app, Msg::Sidebar(SidebarMsg::PaneInventory(session)));
        }
        SidebarMsg::ShowPanel(tab) => {
            app.show_more = false;
            return super::update(app, Msg::SelectTab(tab));
        }
        SidebarMsg::Start(id, launcher) => {
            if let Some(opened) = use_project(app, &id) {
                let started = super::own_account::start(app, launcher, Some(id));
                let shown = super::update(app, Msg::Sessions(super::sessions::SessionsMsg::Show));
                return Task::batch([opened, started, shown]);
            }
        }
        SidebarMsg::ResumeOne(agent, session) => {
            return super::update(app, Msg::Tabs(super::tabs::TabsMsg::Resume(agent, session)));
        }
        SidebarMsg::Resume(id) => {
            if let Some(opened) = use_project(app, &id) {
                app.show_resume = false;
                return Task::batch([opened, super::update(app, Msg::ToggleResume)]);
            }
        }
        SidebarMsg::Files(id) => {
            if let Some(opened) = use_project(app, &id) {
                app.files.set_folder(app.settings.folder.clone());
                let shown = super::update(app, Msg::SetLayout(Layout::Files));
                return Task::batch([opened, shown]);
            }
        }
        SidebarMsg::Copy(name) => return super::clips::copied(app, name),
        SidebarMsg::Close(session) => {
            if let Some(i) = app
                .panes
                .iter()
                .position(|p| p.snapshot.session.0 == session)
            {
                super::panes::ask_close(app, i);
            }
        }
        SidebarMsg::Pin(id, pinned) => change_project(app, &id, |p| p.pinned = pinned),
        SidebarMsg::Move(id, up) => {
            saved(app, &id);
            let shown = super::sidebar_data::displayed(app);
            super::change_settings(app, |s| s.sidebar.move_from_display(&shown, &id, up));
        }
        SidebarMsg::Rename(id) => {
            app.sidebar.rename = find(app, &id).map(|p| (id, p.name));
            return iced::widget::operation::focus(RENAME_ID);
        }
        SidebarMsg::RenameText(text) => {
            if let Some((_, name)) = app.sidebar.rename.as_mut() {
                *name = text;
            }
        }
        SidebarMsg::SaveRename => {
            let typed = app
                .sidebar
                .rename
                .as_ref()
                .map(|(_, n)| n.trim().to_string());
            if typed.is_some_and(|n| !n.is_empty()) {
                if let Some((id, name)) = app.sidebar.rename.take() {
                    change_project(app, &id, |p| p.name = name.trim().to_string());
                }
            }
        }
        SidebarMsg::Remove(id) => app.sidebar.remove = Some(id),
        SidebarMsg::ConfirmRemove => remove(app),
        SidebarMsg::Locate(id) => {
            let Some(project) = find(app, &id) else {
                return Task::none();
            };
            let dialog =
                rfd::AsyncFileDialog::new().set_title(format!("Where is {} now?", project.name));
            let old = project.folder;
            return crate::work::perform(dialog.pick_folder(), move |picked| {
                let picked = picked.map(|f| f.path().display().to_string());
                Msg::Sidebar(SidebarMsg::Located(id.clone(), old.clone(), picked))
            });
        }
        SidebarMsg::Located(id, old, picked) => located(app, &id, &old, picked),
        SidebarMsg::Checked(found) => {
            app.sidebar.checking = false;
            app.sidebar.missing = found
                .into_iter()
                .filter_map(|(folder, there)| (!there).then_some(folder))
                .collect();
        }
    }
    Task::none()
}
