//! The Orchestrator's page: which tab and run it shows, the pictures it holds, and what a press there asks for.
//! Nothing starts from here but the start dialog; keeping or dropping a clean-up is the person's own press.

use super::orchestrator::OrchestratorMsg;
use super::{App, Layout, Msg};
use crate::inbox_items::InboxMsg;
use dawsha_orchestrator::{Action, Run, When};
use iced::widget::image::Handle;
use iced::Task;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The most pictures the page holds at once.
const HELD_MAX: usize = 48;
/// The longest side of a picture in a card, and of the one shown large.
const SMALL: u32 = 720;
const LARGE: u32 = 1600;
const FILE_MAX: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Inbox,
    Running,
    Night,
}

/// The open question before something is dropped or removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    DropWeed { run: String, weed: String },
    RemoveItem(String),
}

/// A picture of the page, by its run and id.
#[derive(Debug, Clone)]
pub enum Pic {
    Loading,
    Ready(Handle),
    Missing,
}

/// The picture shown large.
#[derive(Debug, Clone)]
pub struct Large {
    pub run: String,
    pub id: String,
    pub title: String,
    pub picture: Pic,
}

#[derive(Default)]
pub struct FactoryState {
    pub tab: Tab,
    /// The run the Running tab shows, when there are several.
    pub run: Option<String>,
    /// The run the Last night tab shows.
    pub night: Option<String>,
    /// The findings of the run are shown in place of its line.
    pub broke: bool,
    /// The list of projects under "Start with a goal".
    pub start_menu: bool,
    pub ask: Option<Ask>,
    pub pictures: HashMap<(String, String), Pic>,
    pub large: Option<Large>,
    /// The inbox shows an example, so nothing is gathered over it.
    pub made_up_inbox: bool,
    /// What a call without a return still has to start, such as the look at a project's folder.
    later: Vec<Task<Msg>>,
}

#[derive(Debug, Clone)]
pub enum FactoryMsg {
    Tab(Tab),
    /// Choose the run of the tab on screen.
    Run(String),
    /// Open the page at this run.
    Show(String),
    Broke(bool),
    /// Open the page at the findings of this run.
    Findings(String),
    /// Open the page at the night of this run.
    Night(String),
    StartMenu(bool),
    /// Open the start dialog for this project folder.
    Start(String),
    /// Turn the Orchestrator on.
    Enable,
    /// Take a clean-up into the run's branch.
    Keep {
        run: String,
        weed: String,
    },
    Ask(Ask),
    Confirmed,
    Cancel,
    /// Show a picture large: its run, id and title. None closes it.
    Picture(Option<(String, String, String)>),
    Loaded(String, String, Option<Handle>),
    LoadedLarge(String, String, Option<Handle>),
}

impl App {
    /// The runs of every project for the Running tab: the open ones first, then the newest.
    pub fn factory_runs(&self) -> Vec<&Run> {
        let mut runs: Vec<&Run> = self.orch_runs().iter().map(|run| run.as_ref()).collect();
        runs.sort_by_key(|run| (!run.is_open(), std::cmp::Reverse(run.created)));
        runs
    }

    /// The run the Running tab shows.
    pub fn factory_run(&self) -> Option<&Run> {
        let runs = self.factory_runs();
        let chosen = self.factory.run.as_deref();
        runs.iter()
            .copied()
            .find(|run| Some(run.id.as_str()) == chosen)
            .or(runs.first().copied())
    }

    /// The runs that worked at night, newest first.
    pub fn factory_nights(&self) -> Vec<&Run> {
        let mut runs: Vec<&Run> = self
            .orch_runs()
            .iter()
            .map(|run| run.as_ref())
            .filter(|run| run.when == When::Tonight && run.started.is_some())
            .collect();
        runs.sort_by_key(|run| std::cmp::Reverse(run.started));
        runs
    }

    pub fn factory_night(&self) -> Option<&Run> {
        let runs = self.factory_nights();
        let chosen = self.factory.night.as_deref();
        runs.iter()
            .copied()
            .find(|run| Some(run.id.as_str()) == chosen)
            .or(runs.first().copied())
    }

    /// The run whose pictures the page shows now.
    fn factory_shown(&self) -> Option<&Run> {
        match self.factory.tab {
            Tab::Inbox => None,
            Tab::Running => self.factory_run(),
            Tab::Night => self.factory_night(),
        }
    }
}

/// Closes what Escape may close on the page. None when nothing of it is open.
pub(super) fn dismiss(app: &App) -> Option<Msg> {
    let state = &app.factory;
    let message = if state.ask.is_some() {
        FactoryMsg::Cancel
    } else if state.large.is_some() {
        FactoryMsg::Picture(None)
    } else if state.start_menu {
        FactoryMsg::StartMenu(false)
    } else {
        return None;
    };
    Some(Msg::Factory(message))
}

/// Leaving the page frees its pictures.
pub(super) fn leave(app: &mut App, to: Layout) {
    if to == Layout::Orchestrator {
        return;
    }
    let state = &mut app.factory;
    state.pictures = HashMap::new();
    state.large = None;
    state.start_menu = false;
    state.ask = None;
}

/// The page came on screen: the inbox is read again and the run's pictures are fetched.
pub(super) fn show(app: &mut App) -> Task<Msg> {
    let inbox = if app.factory.made_up_inbox {
        Task::none()
    } else {
        super::orch_inbox::collect(app)
    };
    Task::batch([inbox, load_pictures(app), drain(app)])
}

/// A run began: the page, when it is open, turns to it.
pub(super) fn started(app: &mut App, run: &str) {
    if app.layout == Layout::Orchestrator {
        app.factory.tab = Tab::Running;
        app.factory.run = Some(run.to_owned());
        app.factory.broke = false;
    }
}

/// Opens the start dialog for `project` with `goal` already written.
pub fn open_setup(app: &mut App, project: &str, goal: &str) {
    let look = super::orch_ui::open_setup(app, project.to_owned());
    if let Some(form) = app.orch.setup.as_mut().filter(|_| !goal.trim().is_empty()) {
        let goal: String = goal.chars().take(crate::orch::screen::GOAL_MAX).collect();
        form.goal = iced::widget::text_editor::Content::with_text(&goal);
    }
    app.factory.later.push(look);
}

/// Starts what [`open_setup`] left to be started.
pub(super) fn drain(app: &mut App) -> Task<Msg> {
    Task::batch(std::mem::take(&mut app.factory.later))
}

pub(super) fn update(app: &mut App, message: FactoryMsg) -> Task<Msg> {
    let task = apply(app, message);
    Task::batch([task, drain(app)])
}

fn apply(app: &mut App, message: FactoryMsg) -> Task<Msg> {
    match message {
        FactoryMsg::Tab(tab) => {
            app.factory.tab = tab;
            app.factory.broke = false;
            app.factory.start_menu = false;
            return load_pictures(app);
        }
        FactoryMsg::Run(id) => {
            match app.factory.tab {
                Tab::Night => app.factory.night = Some(id),
                _ => app.factory.run = Some(id),
            }
            app.factory.broke = false;
            return load_pictures(app);
        }
        FactoryMsg::Show(id) => {
            app.factory.tab = Tab::Running;
            app.factory.run = Some(id);
            app.factory.broke = false;
            return super::update(app, Msg::SetLayout(Layout::Orchestrator));
        }
        FactoryMsg::Findings(id) => {
            app.factory.tab = Tab::Running;
            app.factory.run = Some(id);
            app.factory.broke = true;
            return super::update(app, Msg::SetLayout(Layout::Orchestrator));
        }
        FactoryMsg::Night(id) => {
            app.factory.tab = Tab::Night;
            app.factory.night = Some(id);
            return super::update(app, Msg::SetLayout(Layout::Orchestrator));
        }
        FactoryMsg::Broke(on) => {
            app.factory.broke = on;
            return load_pictures(app);
        }
        FactoryMsg::StartMenu(open) => app.factory.start_menu = open,
        FactoryMsg::Start(folder) => {
            app.factory.start_menu = false;
            open_setup(app, &folder, "");
        }
        FactoryMsg::Enable => {
            return super::update(app, Msg::Orchestrator(OrchestratorMsg::Enable(true)));
        }
        FactoryMsg::Keep { run, weed } => return weed_action(app, run, weed, true),
        FactoryMsg::Ask(ask) => app.factory.ask = Some(ask),
        FactoryMsg::Confirmed => match app.factory.ask.take() {
            Some(Ask::DropWeed { run, weed }) => return weed_action(app, run, weed, false),
            Some(Ask::RemoveItem(key)) => {
                return super::orch_inbox::update(app, InboxMsg::Remove(key));
            }
            None => {}
        },
        FactoryMsg::Cancel => app.factory.ask = None,
        FactoryMsg::Picture(open) => return open_large(app, open),
        FactoryMsg::Loaded(run, id, picture) => {
            if let Some(held) = app.factory.pictures.get_mut(&(run, id)) {
                *held = picture.map_or(Pic::Missing, Pic::Ready);
            }
        }
        FactoryMsg::LoadedLarge(run, id, picture) => {
            let large = app.factory.large.as_mut();
            if let Some(large) = large.filter(|large| large.run == run && large.id == id) {
                large.picture = picture.map_or(Pic::Missing, Pic::Ready);
            }
        }
    }
    Task::none()
}

/// Hands the person's keep or drop to the engine. An example run is only looked at.
fn weed_action(app: &mut App, run: String, weed: String, keep: bool) -> Task<Msg> {
    if !app.orch.example.is_empty() {
        return Task::none();
    }
    let action = Action::Weed { run, weed, keep };
    super::update(app, Msg::Orchestrator(OrchestratorMsg::Do(action)))
}

fn open_large(app: &mut App, open: Option<(String, String, String)>) -> Task<Msg> {
    let Some((run, id, title)) = open else {
        app.factory.large = None;
        return Task::none();
    };
    let example = !app.orch.example.is_empty();
    app.factory.large = Some(Large {
        run: run.clone(),
        id: id.clone(),
        title,
        picture: if example { Pic::Missing } else { Pic::Loading },
    });
    if example {
        return Task::none();
    }
    let store = store_folder();
    crate::work::perform(
        async move { read(&store, &run, &id, LARGE).map(|picture| (run, id, picture)) },
        |read| match read {
            Ok((run, id, picture)) => Msg::Factory(FactoryMsg::LoadedLarge(run, id, Some(picture))),
            Err((run, id)) => Msg::Factory(FactoryMsg::LoadedLarge(run, id, None)),
        },
    )
}

fn store_folder() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join("orchestrator")
}

/// The picture ids of a run the page can show: the tasks' and the findings'.
pub fn picture_ids(run: &Run) -> Vec<String> {
    let shots = run
        .tasks
        .iter()
        .flat_map(|task| task.shots.iter().map(|shot| shot.picture.clone()));
    let found = run.findings.iter().filter_map(|f| f.picture.clone());
    let mut ids: Vec<String> = shots
        .chain(found)
        .filter(|id| dawsha_orchestrator::factory::is_picture(id))
        .collect();
    ids.dedup();
    ids.truncate(HELD_MAX);
    ids
}

/// Reads the pictures of the run on screen that are not held yet, off the window's thread.
fn load_pictures(app: &mut App) -> Task<Msg> {
    if app.layout != Layout::Orchestrator || !app.orch.example.is_empty() {
        return Task::none();
    }
    let Some(run) = app.factory_shown() else {
        return Task::none();
    };
    let (run_id, ids) = (run.id.clone(), picture_ids(run));
    let held = &mut app.factory.pictures;
    held.retain(|(run, _), _| *run == run_id);
    let wanted: Vec<String> = ids
        .into_iter()
        .filter(|id| !held.contains_key(&(run_id.clone(), id.clone())))
        .collect();
    let store = store_folder();
    let mut tasks = Vec::new();
    for id in wanted {
        held.insert((run_id.clone(), id.clone()), Pic::Loading);
        let (store, run) = (store.clone(), run_id.clone());
        tasks.push(crate::work::perform(
            async move { read(&store, &run, &id, SMALL).map(|picture| (run, id, picture)) },
            |read| match read {
                Ok((run, id, picture)) => Msg::Factory(FactoryMsg::Loaded(run, id, Some(picture))),
                Err((run, id)) => Msg::Factory(FactoryMsg::Loaded(run, id, None)),
            },
        ));
    }
    Task::batch(tasks)
}

/// Fetches pictures that arrived since the page was opened, such as a task's that was just tried.
pub(super) fn tick(app: &mut App) -> Task<Msg> {
    load_pictures(app)
}

/// One kept picture, shrunk to `side`. The names are checked before any file is touched.
fn read(store: &Path, run: &str, id: &str, side: u32) -> Result<Handle, (String, String)> {
    let gone = || (run.to_owned(), id.to_owned());
    let file = dawsha_orchestrator::store::shot_file(store, run, id).ok_or_else(gone)?;
    let about = std::fs::metadata(&file).map_err(|_| gone())?;
    if !about.is_file() || about.len() > FILE_MAX {
        return Err(gone());
    }
    let bytes = std::fs::read(&file).map_err(|_| gone())?;
    let picture = image::load_from_memory(&bytes).map_err(|_| gone())?;
    let picture = if picture.width().max(picture.height()) > side {
        picture.thumbnail(side, side)
    } else {
        picture
    };
    let (width, height) = (picture.width(), picture.height());
    Ok(Handle::from_rgba(
        width,
        height,
        picture.into_rgba8().into_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ids_dawsha_made_are_ever_asked_for() {
        let mut run = crate::orch::example::run("weeds", "C:\\demo", 0).expect("an example");
        run.tasks[0].shots[0].picture = "..\\..\\secret".to_owned();
        run.findings[0].picture = Some("UPPERCASE00000000000".to_owned());
        let ids = picture_ids(&run);
        assert_eq!(ids.len(), 3);
        assert!(ids
            .iter()
            .all(|id| dawsha_orchestrator::factory::is_picture(id)));
        let store = std::env::temp_dir().join("dawsha-factory-none");
        assert!(read(&store, &run.id, "..\\..\\secret", SMALL).is_err());
    }
}
