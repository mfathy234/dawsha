//! The closed sessions in the Resume list: rename, tag, remove from the list, clear and reopen.

use super::resume_picker::{agent_id, open_pane, title_of, visible};
use super::{App, Msg, ResumeEntry};
use crate::care::{clean_name, Tag};
use dawsha_agents::scan::resume_args;
use iced::{Point, Task};
use serde_json::Value;

/// The field that takes a closed session's new name.
pub fn rename_id() -> iced::widget::Id {
    iced::widget::Id::new("resume-rename")
}

/// What is open over the closed sessions.
#[derive(Debug, Default)]
pub struct ClosedUi {
    /// The session whose actions are listed, and where they were asked for.
    pub menu: Option<(ResumeEntry, Point)>,
    /// The session being renamed, and the name typed so far.
    pub rename: Option<(ResumeEntry, String)>,
    pub ask: Option<Ask>,
    /// The records last taken off the list, for Undo.
    pub removed: Vec<Value>,
}

/// A change to the closed list waiting for its yes.
#[derive(Debug, Clone)]
pub enum Ask {
    Remove(ResumeEntry),
    /// The sessions to start, the day they are listed under and their project's name.
    Reopen(Vec<ResumeEntry>, &'static str, String),
    /// The `(agent, session)` records to take off, and the project's name.
    Clear(Vec<(String, String)>, String),
}

#[derive(Debug, Clone)]
pub enum ClosedMsg {
    Menu(ResumeEntry),
    CloseMenu,
    Rename(ResumeEntry),
    Name(String),
    SaveName,
    CopyName(ResumeEntry),
    Tag(ResumeEntry, Option<Tag>),
    Ask(Ask),
    Yes,
    No,
    Undo,
    /// The folders of the sessions to reopen were checked.
    Checked(Vec<(ResumeEntry, Result<String, String>)>),
}

/// Whether the session is on the closed list and not open now.
pub fn is_closed(app: &App, entry: &ResumeEntry) -> bool {
    let agent = agent_id(entry.session.agent);
    app.settings.care.kept(agent, &entry.session.id).is_some()
        && open_pane(app, &entry.session.id).is_none()
}

/// The closed sessions of the chosen project, as `(agent, session)`, and the project's name.
pub fn closed_of_project(app: &App) -> Option<(Vec<(String, String)>, String)> {
    let folder = app.resume_project.as_deref()?;
    let project = super::sidebar::projects(app)
        .into_iter()
        .find(|project| crate::recent::same(&project.folder, folder))?;
    let keys: Vec<(String, String)> = super::tabs::closed_sessions(app)
        .into_iter()
        .filter(|kept| kept.project == project.id)
        .map(|kept| (kept.agent, kept.session))
        .collect();
    (!keys.is_empty()).then_some((keys, project.name))
}

pub(super) fn update(app: &mut App, message: ClosedMsg) -> Task<Msg> {
    let menu = app.resume_ui.closed.menu.take();
    match message {
        ClosedMsg::Menu(entry) => {
            app.resume_ui.closed.menu = Some((entry, app.cursor_position));
        }
        ClosedMsg::CloseMenu => {}
        ClosedMsg::Rename(entry) => {
            let name = title_of(app, &entry);
            app.resume_ui.closed.rename = Some((entry, name));
            return iced::widget::operation::focus(rename_id());
        }
        ClosedMsg::Name(text) => {
            app.resume_ui.closed.menu = menu;
            if let Some((_, name)) = app.resume_ui.closed.rename.as_mut() {
                *name = text;
            }
        }
        ClosedMsg::SaveName => save_name(app),
        ClosedMsg::CopyName(entry) => {
            let name = title_of(app, &entry);
            return super::clips::copied(app, name);
        }
        ClosedMsg::Tag(entry, tag) => {
            let agent = agent_id(entry.session.agent);
            super::change_settings(app, |s| {
                s.care.relabel((agent, &entry.session.id), None, tag);
            });
        }
        ClosedMsg::Ask(ask) => app.resume_ui.closed.ask = Some(ask),
        ClosedMsg::No => app.resume_ui.closed.ask = None,
        ClosedMsg::Yes => return confirmed(app),
        ClosedMsg::Undo => {
            let removed = std::mem::take(&mut app.resume_ui.closed.removed);
            super::change_settings(app, |s| s.care.put_back(removed));
        }
        ClosedMsg::Checked(found) => reopen(app, found),
    }
    Task::none()
}

fn save_name(app: &mut App) {
    let Some((entry, typed)) = app.resume_ui.closed.rename.take() else {
        return;
    };
    let Some(name) = clean_name(&typed) else {
        return;
    };
    if name == title_of(app, &entry) {
        return;
    }
    let agent = agent_id(entry.session.agent);
    let tag = app
        .settings
        .care
        .kept(agent, &entry.session.id)
        .and_then(|(_, tag)| tag);
    super::change_settings(app, |s| {
        s.care.relabel((agent, &entry.session.id), Some(&name), tag);
    });
}

fn confirmed(app: &mut App) -> Task<Msg> {
    match app.resume_ui.closed.ask.take() {
        Some(Ask::Remove(entry)) => {
            let agent = agent_id(entry.session.agent).to_owned();
            remove(app, vec![(agent, entry.session.id)]);
        }
        Some(Ask::Clear(keys, _)) => remove(app, keys),
        Some(Ask::Reopen(mut entries, _, _)) => {
            entries.sort_by_key(|entry| entry.session.modified);
            return crate::work::perform(
                async move {
                    entries
                        .into_iter()
                        .map(|entry| {
                            let folder = super::resume::checked_folder(&entry.folder);
                            (entry, folder)
                        })
                        .collect()
                },
                |found| {
                    Msg::Picker(super::resume_picker::PickerMsg::Closed(ClosedMsg::Checked(
                        found,
                    )))
                },
            );
        }
        None => {}
    }
    Task::none()
}

/// Takes records off the closed list. The agent's own logs are never touched.
fn remove(app: &mut App, keys: Vec<(String, String)>) {
    let mut removed = Vec::new();
    super::change_settings(app, |s| removed = s.care.take_off(&keys));
    app.resume_ui.closed.removed = removed;
}

fn reopen(app: &mut App, found: Vec<(ResumeEntry, Result<String, String>)>) {
    for (entry, folder) in found {
        if open_pane(app, &entry.session.id).is_some() {
            continue;
        }
        match folder {
            Ok(folder) => {
                let index = match entry.session.agent {
                    dawsha_agents::scan::Agent::Claude => 1,
                    dawsha_agents::scan::Agent::Codex => 2,
                    dawsha_agents::scan::Agent::Agy => 3,
                };
                let args = resume_args(entry.session.agent, &entry.session.id);
                super::launch::spawn_launcher(app, index, args, folder);
                app.show_resume = false;
            }
            Err(error) => app.status = error,
        }
    }
}

/// The closed session the list's selection stands on.
pub(super) fn selected_closed(app: &App) -> Option<ResumeEntry> {
    visible(app)
        .get(app.resume_ui.selected)
        .filter(|entry| is_closed(app, entry))
        .map(|entry| (*entry).clone())
}
