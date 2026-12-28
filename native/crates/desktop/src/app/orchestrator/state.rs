//! What the screens read of the Orchestrator, and what the engine holds between ticks.

use super::launch::Launch;
use super::saver::Saver;
use super::tools::PendingAsk;
use super::watch::Watch;
use crate::mcp_attach::McpEntry;
use dawsha_core::ids::SessionId;
use dawsha_orchestrator::rules::Rules;
use dawsha_orchestrator::store::{Loaded, Store};
use dawsha_orchestrator::{Run, RunState, Task, TaskState};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// The run a session belongs to, and its task; no task for the Orchestrator's own session.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub run: &'a Arc<Run>,
    pub task: Option<&'a Task>,
}

/// One run's task, as the engine keys what it holds about it.
pub(super) type TaskKey = (String, String);

#[derive(Default)]
pub(super) struct Engine {
    /// None until the saved runs were read; nothing starts before.
    pub saver: Option<Saver>,
    /// Chat messages still queued for a task that is moving to another agent, with their send times.
    pub carried: HashMap<TaskKey, Vec<(String, Option<i64>)>>,
    /// The server entries of the Orchestrator's session and of a task's.
    pub entries: Option<(McpEntry, McpEntry)>,
    /// Sessions that outlived the window have been looked for.
    pub recovered: bool,
    pub first_tick: Option<Instant>,
    pub scanned: Option<Instant>,
    pub launches: Vec<Launch>,
    pub asks: Vec<PendingAsk>,
    /// The tasks whose checks or merge run off the window's thread.
    pub jobs: HashSet<TaskKey>,
    /// Passed work that waits for the Orchestrator's word, and until when.
    pub reviews: HashMap<TaskKey, Instant>,
    pub watches: HashMap<TaskKey, Watch>,
    /// The tasks whose agents try them in the app now.
    pub trials: HashMap<TaskKey, super::factory::Trial>,
    /// What a fix said its new test guards, until the fix is merged.
    pub said: HashMap<TaskKey, String>,
    pub requests: u64,
    /// The sessions the person typed into while a start was under way.
    pub typed: BTreeSet<SessionId>,
    /// Sessions that may not have full access, whose panes are not there yet.
    pub to_cap: HashSet<SessionId>,
    /// Sessions whose first prompt was left to the person, by run and task, with the words still to say to them.
    pub held: HashMap<(String, Option<String>), Vec<String>>,
    /// Runs paused at a restart only because the Orchestrator's session was not there.
    pub lost_planner: HashSet<String>,
    pub pasting: bool,
    /// What a phone's request started, for the next tick to run.
    pub later: Vec<iced::Task<crate::app::Msg>>,
}

/// Why a second run cannot start in a project.
pub(in crate::app) const BUSY: &str = "This project already has work under way.";

#[derive(Default)]
pub struct State {
    /// Every run that is on the list, oldest first.
    pub runs: Vec<Arc<Run>>,
    pub(super) rules: Rules,
    places: HashMap<SessionId, (String, Option<String>)>,
    pub(super) engine: Engine,
}

impl std::fmt::Debug for State {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("State").field("runs", &self.runs).finish()
    }
}

impl State {
    /// The project's rules, the person's and the learnt ones.
    pub fn rules(&self, project: &str) -> &[String] {
        self.rules.of(project)
    }

    pub fn set_rules(&mut self, project: &str, rules: Vec<String>) {
        self.rules
            .projects
            .insert(dawsha_orchestrator::rules::key(project), rules);
    }

    pub fn run(&self, id: &str) -> Option<&Arc<Run>> {
        self.runs.iter().find(|run| run.id == id)
    }

    /// The newest run of a project that is still on the list.
    pub fn run_for(&self, project: &str) -> Option<&Arc<Run>> {
        let wanted = dawsha_orchestrator::rules::key(project);
        self.runs
            .iter()
            .rev()
            .find(|run| dawsha_orchestrator::rules::key(&run.project) == wanted)
    }

    /// Whether a project has a run that is not over yet. It can have one at a time.
    pub fn has_open_run(&self, project: &str) -> bool {
        self.run_for(project).is_some_and(|run| run.is_open())
    }

    /// The folders of every run that is not over: its tasks' worktrees and the one their work is collected in. A
    /// paused run has no session in them, and still needs them.
    pub fn folders(&self) -> Vec<String> {
        let store = self.engine.saver.as_ref().map(|saver| &saver.store);
        self.runs
            .iter()
            .filter(|run| run.is_open())
            .flat_map(|run| {
                let collected = store
                    .map(|store| store.folder().join("work").join(&run.id))
                    .map(|folder| folder.to_string_lossy().into_owned());
                run.tasks
                    .iter()
                    .filter_map(|task| task.worktree.clone())
                    .chain(collected)
            })
            .collect()
    }

    /// Whether the saved runs are known, or there are none to know because it is off.
    pub fn settled(&self, enabled: bool) -> bool {
        !enabled || self.engine.saver.is_some()
    }

    pub fn run_of(&self, session: SessionId) -> Option<Place<'_>> {
        let (run, task) = self.places.get(&session)?;
        let run = self.run(run)?;
        let task = match task {
            Some(id) => Some(run.task(id)?),
            None => None,
        };
        Some(Place { run, task })
    }

    /// Whether a task has a question out that nobody answered yet.
    pub fn waits_on_question(&self, run: &str, task: &str) -> bool {
        let held = self
            .engine
            .asks
            .iter()
            .any(|ask| ask.run == run && ask.task == task);
        let asked = self.run(run).is_some_and(|run| {
            run.questions
                .iter()
                .any(|q| q.answer.is_none() && q.task.as_deref() == Some(task))
        });
        held || asked
    }

    /// Whether a task of an open run is at work or waits at its limit.
    pub fn tasks_open(&self) -> bool {
        self.runs.iter().filter(|run| run.is_open()).any(|run| {
            run.tasks
                .iter()
                .any(|t| matches!(t.state, TaskState::Working | TaskState::Limited { .. }))
        })
    }

    /// The open session of a run's task, or of its Orchestrator when no task is named.
    pub fn session_of(&self, run: &str, task: Option<&str>) -> Option<SessionId> {
        self.places
            .iter()
            .filter(|(_, (of, held))| of == run && held.as_deref() == task)
            .map(|(session, _)| *session)
            .max_by_key(|session| session.0)
    }

    /// Says which run and task a session belongs to.
    pub fn bind(&mut self, session: SessionId, run: &str, task: Option<&str>) {
        self.places
            .insert(session, (run.to_string(), task.map(str::to_string)));
    }

    pub(super) fn unbind(&mut self, session: SessionId) {
        self.places.remove(&session);
    }

    /// Puts a run on the list, or replaces the one with its id.
    pub fn put(&mut self, run: Arc<Run>) {
        match self.runs.iter_mut().find(|held| held.id == run.id) {
            Some(held) => *held = run,
            None => self.runs.push(run),
        }
    }

    /// Takes a run off the list.
    pub fn take(&mut self, id: &str) {
        self.runs.retain(|run| run.id != id);
        self.places.retain(|_, (run, _)| run != id);
    }

    /// Forgets the sessions that are no longer open.
    pub fn keep(&mut self, open: impl Fn(SessionId) -> bool) {
        self.places.retain(|session, _| open(*session));
    }

    /// Takes in what was on disk. Runs made since the start stay.
    pub(super) fn take_in(&mut self, loaded: Loaded, saver: Saver) {
        let new: Vec<Arc<Run>> = self
            .runs
            .drain(..)
            .filter(|run| !loaded.runs.iter().any(|saved| saved.id == run.id))
            .collect();
        self.runs = loaded.runs.into_iter().map(Arc::new).chain(new).collect();
        self.rules = loaded.rules;
        // With nothing saved there is no session to look for first.
        self.engine.recovered |= self.runs.is_empty();
        self.engine.saver = Some(saver);
    }

    /// Reads the saved runs from `folder` at once. The window does this off its own thread.
    pub fn open(&mut self, folder: PathBuf) -> Vec<String> {
        let store = Store::new(folder);
        let loaded = store.load();
        let problems = loaded.problems.clone();
        self.take_in(loaded, Saver::new(store));
        problems
    }

    /// Waits until every change is on disk.
    pub fn flush(&self) {
        if let Some(saver) = &self.engine.saver {
            saver.flush();
        }
    }

    /// Whether work is under way, or waits for tonight, so the PC should stay awake.
    pub fn busy(&self) -> bool {
        self.runs.iter().any(|run| match run.state {
            RunState::Scheduled => true,
            RunState::Working => run
                .tasks
                .iter()
                .any(|task| matches!(task.state, TaskState::Working | TaskState::Checking)),
            _ => false,
        })
    }

    /// A run set for tonight carries on after a usage limit, whatever the setting for other sessions says.
    pub fn tonight_open(&self) -> bool {
        self.runs
            .iter()
            .any(|run| run.is_open() && run.when == dawsha_orchestrator::When::Tonight)
    }

    pub fn carries(&self, session: SessionId) -> bool {
        // Dawsha started a task's session itself, so it carries on there when nobody else can take over.
        self.run_of(session).is_some_and(|place| {
            place.run.is_open()
                && (place.task.is_some() || place.run.when == dawsha_orchestrator::When::Tonight)
        })
    }
}
