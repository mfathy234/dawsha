//! The night's clean-ups: each one an agent hands in is checked and committed by Dawsha on the weeding branch, or put
//! back. It enters the run's branch only when the person keeps it.

use super::change::{put, run_of};
use super::checks::{self, Folders};
use super::factory::{FactoryMsg, Of};
use super::git::{self, WeedMade};
use super::tools::{read, send, Caller};
use super::{finish, launch, OrchestratorMsg};
use crate::app::{App, Msg};
use dawsha_cli::Reply;
use dawsha_orchestrator::factory::{Kept, WEEDS_MAX};
use dawsha_orchestrator::{prompts, steps, TaskState};
use dawsha_services::run_commands::RunOverride;
use iced::Task;
use serde::Deserialize;
use serde_json::json;
use std::path::Path;
use std::sync::mpsc::Sender;

const ENOUGH: &str = "That was the last clean-up of this night. Call `report` with finished true.";

/// What checking one clean-up takes.
#[derive(Debug, Clone)]
pub struct Look {
    pub project: String,
    pub worktree: String,
    pub title: String,
    pub checks: Vec<String>,
    pub saved: Vec<RunOverride>,
    /// The rewritten check definitions the person agreed to run, and refused.
    pub agreed: Vec<String>,
    pub refused: Vec<String>,
}

/// Why a clean-up was put back, in words for its agent.
fn refused(input: &Look, files: &[String], why: &str) -> String {
    match git::put_back(&input.worktree, files) {
        Ok(()) => format!("Your change was put back. {why}"),
        Err(error) => format!("{why} Put your change back yourself: {error}"),
    }
}

/// Runs the run's checks on what the worktree changed since its last clean-up and commits it as one commit. A change
/// that fails them, or that changes how a check runs, is put back. Slow, so never on the window's thread.
pub fn look(input: &Look) -> Result<WeedMade, String> {
    let files = git::uncommitted(&input.worktree)?;
    if files.is_empty() {
        return Err("Nothing changed since the last clean-up.".into());
    }
    let prefix = git::prefix(&input.project)?;
    let work = Path::new(&input.worktree).join(&prefix);
    let folders = Folders {
        project: Path::new(&input.project),
        work: &work,
        agreed: &input.agreed,
        refused: &input.refused,
    };
    let (checks, rewritten) = checks::run(folders, &input.checks, &input.saved);
    if let Some(rewritten) = rewritten {
        let why = format!(
            "A clean-up does not change how a check runs ({}).",
            rewritten.files.join(", ")
        );
        return Err(refused(input, &files, &why));
    }
    if checks.iter().any(|check| !check.passed) {
        let why = prompts::failures(&checks);
        return Err(refused(input, &files, &why));
    }
    let message = format!("Weed: {}", input.title);
    if let Err(error) = git::commit(&input.project, &input.worktree, &files, &message) {
        return Err(refused(input, &files, &error));
    }
    git::last_commit(&input.worktree)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Handed {
    title: String,
}

/// The tool `weed`: the answer goes out once the checks ran.
pub(super) fn begin(
    app: &mut App,
    caller: &Caller,
    arguments: &str,
    reply: Sender<Reply>,
) -> Task<Msg> {
    match start(app, caller, arguments, &reply) {
        Ok(task) => task,
        Err(error) => {
            send(app, &reply, Err(error));
            Task::none()
        }
    }
}

fn start(
    app: &mut App,
    caller: &Caller,
    arguments: &str,
    reply: &Sender<Reply>,
) -> Result<Task<Msg>, String> {
    let handed: Handed = read(arguments)?;
    let title = handed.title.trim().to_string();
    if title.is_empty() {
        return Err("Give the clean-up a short title.".into());
    }
    let run = run_of(app, &caller.run).ok_or("This work has ended.")?;
    let id = caller.task.clone().unwrap_or_default();
    let task = run.task(&id).ok_or("There is no such task.")?;
    if task.state != TaskState::Working {
        return Err("This task is not working now.".into());
    }
    if !steps::weed_room(&run) {
        return Err(ENOUGH.into());
    }
    let worktree = task.worktree.clone().ok_or("The task has no worktree.")?;
    let of = Of::new(&caller.run, &id);
    if !app.orchestrator.engine.jobs.insert(of.key()) {
        return Err("Dawsha is still checking your last clean-up. Wait for its answer.".into());
    }
    let (agreed, refused) = finish::answered(&run);
    let input = Look {
        project: run.project.clone(),
        worktree,
        title: title.clone(),
        checks: run.checks.clone(),
        saved: app.settings.run_commands.clone(),
        agreed,
        refused,
    };
    let reply = reply.clone();
    Ok(crate::work::perform(
        async move { look(&input) },
        move |result| {
            let message = FactoryMsg::Weeded(of, title, result, reply);
            Msg::Orchestrator(OrchestratorMsg::Factory(message))
        },
    ))
}

/// A clean-up was checked and committed, or put back.
pub(super) fn weeded(
    app: &mut App,
    of: &Of,
    title: &str,
    result: Result<WeedMade, String>,
    reply: &Sender<Reply>,
) {
    app.orchestrator.engine.jobs.remove(&of.key());
    let kept = result.and_then(|made| {
        let run = run_of(app, &of.run).ok_or("This work has ended.")?;
        let lines = (made.added, made.removed);
        let next = steps::weeded(&run, title, &made.files, lines, &made.commit)?;
        let left = WEEDS_MAX.saturating_sub(next.weeds.len());
        put(app, next);
        let next = if left == 0 {
            ENOUGH
        } else {
            "It is committed and waits for the person. Go on with the next one, or call `report` with finished true."
        };
        Ok(json!({ "kept": true, "left": left, "next": next }))
    });
    send(app, reply, kept);
}

/// The person keeps a clean-up or drops it. Keeping takes its one commit into the run's branch, off the window's
/// thread; dropping only marks it.
pub(super) fn decide(app: &mut App, id: &str, weed: &str, keep: bool) -> Result<Task<Msg>, String> {
    let run = run_of(app, id).ok_or("That work is no longer on the list.")?;
    if !keep {
        put(app, steps::weed_set(&run, weed, Kept::Dropped)?);
        return Ok(Task::none());
    }
    // Asked of the rules first, so a clean-up that is in already is not taken twice.
    steps::weed_set(&run, weed, Kept::Kept)?;
    let held = run.weeds.iter().find(|held| held.id == weed);
    let commit = held.map(|held| held.commit.clone()).unwrap_or_default();
    let collect = launch::collect_folder(app, id)
        .ok_or("The Orchestrator is still reading its saved work. Try again.")?;
    let key = (id.to_string(), format!("weed {weed}"));
    if !app.orchestrator.engine.jobs.insert(key) {
        return Ok(Task::none());
    }
    let (project, branch) = (run.project.clone(), run.branch.clone());
    let (id, weed) = (id.to_string(), weed.to_string());
    Ok(crate::work::perform(
        async move { git::keep_weed(&project, &collect, &branch, &commit) },
        move |result| {
            let message = FactoryMsg::Kept(id, weed, result);
            Msg::Orchestrator(OrchestratorMsg::Factory(message))
        },
    ))
}

/// The clean-up is in the run's branch, or why not.
pub(super) fn kept(app: &mut App, id: &str, weed: &str, result: Result<(), String>) {
    let key = (id.to_string(), format!("weed {weed}"));
    app.orchestrator.engine.jobs.remove(&key);
    let done = result.and_then(|()| {
        let run = run_of(app, id).ok_or("That work is no longer on the list.")?;
        steps::weed_set(&run, weed, Kept::Kept)
    });
    match done {
        Ok(next) => put(app, next),
        Err(error) => app.status = error,
    }
}
