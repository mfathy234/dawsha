//! "All projects": the request names of every recent project, read only; opening one moves to that project.

use super::{HttpMsg, HttpPage};
use crate::app::{App, Msg};
use iced::Task;
use std::collections::HashSet;
use std::path::Path;

/// One collection of a listed project: id, name and its requests as id, method and name.
#[derive(Debug, Clone)]
pub struct ListedCollection {
    pub id: String,
    pub name: String,
    pub requests: Vec<(String, String, String)>,
}

#[derive(Debug, Clone)]
pub struct Project {
    /// None is the personal workspace.
    pub folder: Option<String>,
    pub collections: Vec<ListedCollection>,
}

#[derive(Debug, Clone, Default)]
pub struct AllProjects {
    pub projects: Vec<Project>,
    pub open: HashSet<Option<String>>,
    pub loading: bool,
}

#[derive(Debug, Clone)]
pub enum ProjectsMsg {
    Show(bool),
    Listed(Vec<Project>),
    Toggle(Option<String>),
    /// Project, collection and request.
    Open(Option<String>, String, String),
}

fn list(folder: Option<String>) -> Project {
    // Network and device paths are refused before any file call.
    let local = folder
        .as_deref()
        .is_none_or(|folder| dawsha_core::local_path::is_local(std::path::Path::new(folder)));
    let workspace = local
        .then(|| dawsha_http::load_workspace(&dawsha_http::workspace_root(folder.as_deref())))
        .and_then(Result::ok)
        .unwrap_or_default();
    let collections = workspace["collections"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|collection| {
            let text = |value: &serde_json::Value| value.as_str().unwrap_or("").to_owned();
            ListedCollection {
                id: text(&collection["id"]),
                name: text(&collection["name"]),
                requests: collection["requests"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(id, request)| {
                        (id.clone(), text(&request["method"]), text(&request["name"]))
                    })
                    .collect(),
            }
        })
        .collect();
    Project {
        folder,
        collections,
    }
}

/// Opens what was chosen in another project, once that project is loaded.
pub(super) fn open_pending(app: &mut App) -> Task<Msg> {
    if app.http.workspace.is_none() {
        return Task::none();
    }
    if let Some(ask) = app.http.edit_after_load.take() {
        if Path::new(&ask.project) == Path::new(app.http.owner.as_deref().unwrap_or("")) {
            return super::edit_agent_request(app, &ask);
        }
    }
    if let Some((folder, call)) = app.http.call_after_load.take() {
        if folder == app.http.owner {
            return super::quick::open_call(app, &call);
        }
    }
    let Some((folder, collection, request)) = app.http.open_after_load.take() else {
        return Task::none();
    };
    if folder != app.http.owner {
        return Task::none();
    }
    super::update(app, HttpMsg::SelectRequestInCollection(collection, request))
}

pub(super) fn update(app: &mut App, message: ProjectsMsg) -> Task<Msg> {
    match message {
        ProjectsMsg::Show(false) => app.http.all_projects = None,
        ProjectsMsg::Show(true) => {
            app.http.menu = None;
            app.http.page = HttpPage::Collections;
            app.http.all_projects = Some(AllProjects {
                loading: true,
                ..AllProjects::default()
            });
            let folders: Vec<Option<String>> = std::iter::once(None)
                .chain(app.settings.recent_folders.iter().cloned().map(Some))
                .collect();
            return crate::work::perform(
                async move {
                    std::thread::spawn(move || folders.into_iter().map(list).collect())
                        .join()
                        .unwrap_or_default()
                },
                |projects| Msg::Http(HttpMsg::Projects(ProjectsMsg::Listed(projects))),
            );
        }
        ProjectsMsg::Listed(projects) => {
            if let Some(all) = &mut app.http.all_projects {
                all.projects = projects;
                all.loading = false;
                all.open.insert(app.http.owner.clone());
            }
        }
        ProjectsMsg::Toggle(folder) => {
            if let Some(all) = &mut app.http.all_projects {
                if !all.open.remove(&folder) {
                    all.open.insert(folder);
                }
            }
        }
        ProjectsMsg::Open(folder, collection, request) => {
            app.http.all_projects = None;
            if folder == app.http.owner {
                return super::update(app, HttpMsg::SelectRequestInCollection(collection, request));
            }
            app.http.open_after_load = Some((folder.clone(), collection, request));
            return super::update(app, HttpMsg::SwitchWorkspace(folder));
        }
    }
    Task::none()
}
