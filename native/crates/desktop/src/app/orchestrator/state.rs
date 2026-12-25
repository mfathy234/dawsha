//! What the screens read of the Orchestrator.

use dawsha_core::ids::SessionId;
use dawsha_orchestrator::{Run, Task};
use std::collections::HashMap;
use std::sync::Arc;

/// The run a session belongs to, and its task; no task for the Orchestrator's own session.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub run: &'a Arc<Run>,
    pub task: Option<&'a Task>,
}

#[derive(Debug, Default)]
pub struct State {
    /// Every run that is on the list, oldest first.
    pub runs: Vec<Arc<Run>>,
    rules: HashMap<String, Vec<String>>,
    places: HashMap<SessionId, (String, Option<String>)>,
}

/// One project folder, however it was written.
fn key(project: &str) -> String {
    project
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

impl State {
    /// The project's rules, the person's and the learnt ones.
    pub fn rules(&self, project: &str) -> &[String] {
        self.rules.get(&key(project)).map_or(&[], Vec::as_slice)
    }

    pub fn set_rules(&mut self, project: &str, rules: Vec<String>) {
        self.rules.insert(key(project), rules);
    }

    pub fn run(&self, id: &str) -> Option<&Arc<Run>> {
        self.runs.iter().find(|run| run.id == id)
    }

    /// The newest run of a project that is still on the list.
    pub fn run_for(&self, project: &str) -> Option<&Arc<Run>> {
        let wanted = key(project);
        self.runs
            .iter()
            .rev()
            .find(|run| key(&run.project) == wanted)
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
}
