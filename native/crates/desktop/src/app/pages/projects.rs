//! The Projects page's messages: the list and its menu, and the reads behind the rows.

use super::{instructions, tasks, PageMsg};
use crate::app::{App, Msg};
use crate::frame::project::Project;
use crate::projects_page::{self, Facts};
use dawsha_core::local_path::is_local;
use iced::Task;
use std::collections::HashMap;
use std::path::Path;

/// The key a project's default agent is saved under, as Dawsha 1 writes it.
const DEFAULT_AGENT: &str = "defaultAgent";
/// The default agents, with the launcher each one starts.
pub const AGENTS: [(&str, &str, usize); 3] = [
    ("claude", "Claude Code", 1),
    ("codex", "Codex", 2),
    ("agy", "Antigravity", 3),
];

/// The page's three tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Projects,
    Tasks,
    Instructions,
}

/// A message of the Projects page.
#[derive(Debug, Clone)]
pub enum ProjectsMsg {
    Show(Tab),
    Search(String),
    Facts(HashMap<String, Facts>),
    /// Open a row's menu, or close it.
    Menu(Option<String>),
    /// Close the menu, then run this.
    Pick(Box<Msg>),
    DefaultAgent(String, &'static str),
    /// Start the project's default agent.
    NewSession(String),
    Explore(String),
    Explored(Result<(), String>),
    Setup(String),
}

/// What the Projects tab shows.
#[derive(Default)]
pub struct ProjectsState {
    pub tab: Tab,
    pub search: String,
    pub facts: HashMap<String, Facts>,
    /// The project whose menu is open.
    pub menu: Option<String>,
}

/// The agent the project starts, by its saved id.
pub fn default_agent(project: &Project) -> (&'static str, &'static str, usize) {
    let saved = project.extra.get(DEFAULT_AGENT).and_then(|v| v.as_str());
    AGENTS
        .into_iter()
        .find(|(id, ..)| Some(*id) == saved)
        .unwrap_or(AGENTS[0])
}

/// Reads branches and worktrees again, off the window's thread.
pub(super) fn read(app: &mut App) -> Task<Msg> {
    let folders: Vec<String> = crate::app::sidebar::projects(app)
        .into_iter()
        .map(|project| project.folder)
        .collect();
    crate::work::perform(
        async move { projects_page::read_facts(&folders) },
        |facts| Msg::Page(PageMsg::Projects(ProjectsMsg::Facts(facts))),
    )
}

fn explore(folder: String) -> Result<(), String> {
    let path = Path::new(&folder);
    if !is_local(path) || !path.is_dir() {
        return Err(format!("The folder {folder} could not be opened."));
    }
    std::process::Command::new("explorer")
        .arg(crate::path_utils::plain_path(path))
        .spawn()
        .map(|_| ())
        .map_err(|_| format!("The folder {folder} could not be opened."))
}

pub(super) fn update(app: &mut App, message: ProjectsMsg) -> Task<Msg> {
    let state = &mut app.pages.projects;
    match message {
        ProjectsMsg::Show(tab) => {
            state.tab = tab;
            state.menu = None;
            return match tab {
                Tab::Projects => read(app),
                Tab::Tasks => tasks::show(app),
                Tab::Instructions => instructions::show(app),
            };
        }
        ProjectsMsg::Search(text) => state.search = text,
        ProjectsMsg::Facts(facts) => state.facts = facts,
        ProjectsMsg::Menu(id) => state.menu = id,
        ProjectsMsg::Pick(next) => {
            state.menu = None;
            return super::super::update(app, *next);
        }
        ProjectsMsg::DefaultAgent(id, agent) => {
            state.menu = None;
            crate::app::sidebar_actions::change_project(app, &id, |project| {
                project
                    .extra
                    .insert(DEFAULT_AGENT.to_string(), agent.into());
            });
        }
        ProjectsMsg::NewSession(id) => {
            if let Some(project) = crate::app::sidebar_actions::find(app, &id) {
                let start = crate::app::sidebar::SidebarMsg::Start(id, default_agent(&project).2);
                return super::super::update(app, Msg::Sidebar(start));
            }
        }
        ProjectsMsg::Explore(folder) => {
            state.menu = None;
            return crate::work::perform(async move { explore(folder) }, |result| {
                Msg::Page(PageMsg::Projects(ProjectsMsg::Explored(result)))
            });
        }
        ProjectsMsg::Explored(result) => {
            if let Err(error) = result {
                app.status = error;
            }
        }
        ProjectsMsg::Setup(id) => {
            state.menu = None;
            if crate::app::sidebar_actions::use_project(app, &id).is_some() {
                let section =
                    Msg::SettingsSectionChanged(crate::app::SettingsSection::ProjectSetup);
                let open =
                    (!app.show_settings).then(|| super::super::update(app, Msg::ToggleSettings));
                let chosen = super::super::update(app, section);
                return Task::batch(open.into_iter().chain([chosen]));
            }
        }
    }
    Task::none()
}
