//! What happens to a finished task: its files are compared with the list, the checks run in its worktree, the work is
//! committed, the Orchestrator accepts it and it is merged into the run's branch. A round that fails goes back.

use super::change::{advance, change, end_session, now_ms, open_session, put, run_of, tell};
use super::checks::{self, Folders, Rewritten};
use super::git::{self, Merged, TaskPlace};
use super::{factory, launch, OrchestratorMsg};
use crate::app::{App, Msg};
use dawsha_orchestrator::ladder::Next;
use dawsha_orchestrator::{flow, paths, prompts, questions, AnsweredBy, Check, Run, TaskState};
use dawsha_services::run_commands::RunOverride;
use iced::Task;
use std::path::Path;
use std::time::{Duration, Instant};

/// How long the Orchestrator has to look at passed work before it is taken as it is.
const REVIEW_WAIT: Duration = Duration::from_secs(10 * 60);

/// What looking at a finished task takes.
#[derive(Debug, Clone)]
pub struct Look {
    pub project: String,
    pub worktree: String,
    pub branch: String,
    pub run_branch: String,
    pub may_change: Vec<String>,
    pub checks: Vec<String>,
    pub saved: Vec<RunOverride>,
    pub message: String,
    /// The rewritten check definitions the person agreed to run, and refused.
    pub agreed: Vec<String>,
    pub refused: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspected {
    pub changed: Vec<String>,
    pub checks: Vec<Check>,
    /// The checks wait for the person: the worktree defines them differently.
    pub rewritten: Option<Rewritten>,
}

impl Inspected {
    pub fn passed(&self) -> bool {
        self.rewritten.is_none() && self.checks.iter().all(|check| check.passed)
    }
}

fn failed(name: &str, output: String) -> Check {
    Check {
        name: name.to_string(),
        passed: false,
        output,
    }
}

/// A file as the plan names it: from the project's folder, which may sit inside its repository.
fn from_project(file: &str, prefix: &str) -> String {
    file.strip_prefix(prefix).map_or_else(
        || format!("{}{file}", "../".repeat(prefix.matches('/').count())),
        str::to_string,
    )
}

/// Compares, checks and commits. Slow, so never on the window's thread.
pub fn look(input: &Look) -> Result<Inspected, String> {
    let prefix = git::prefix(&input.project)?;
    let files = git::changed(&input.worktree, &input.branch, &input.run_branch)?;
    let changed: Vec<String> = files.iter().map(|f| from_project(f, &prefix)).collect();
    let outside = paths::outside(&input.may_change, &changed);
    let (mut checks, rewritten) = if outside.is_empty() {
        let work = Path::new(&input.worktree).join(&prefix);
        let folders = Folders {
            project: Path::new(&input.project),
            work: &work,
            agreed: &input.agreed,
            refused: &input.refused,
        };
        checks::run(folders, &input.checks, &input.saved)
    } else {
        let list = outside.join(", ");
        let check = failed(
            "Files it may change",
            format!("Changed outside the task's list: {list}. Put these files back as they were."),
        );
        (vec![check], None)
    };
    if checks.iter().all(|check| check.passed) {
        if let Err(error) = git::commit(&input.project, &input.worktree, &files, &input.message) {
            checks.push(failed("Commit", error));
        }
    }
    Ok(Inspected {
        changed,
        checks,
        rewritten,
    })
}

/// The check definitions of a run the person answered about: agreed, and refused.
pub(super) fn answered(run: &Run) -> (Vec<String>, Vec<String>) {
    let mut both = (Vec::new(), Vec::new());
    for q in &run.questions {
        let (true, Some(AnsweredBy::Person)) =
            (q.text.starts_with(questions::REWRITTEN), q.answered_by)
        else {
            continue;
        };
        let Some(digest) = q
            .text
            .rsplit_once('[')
            .map(|(_, rest)| rest.trim_end_matches(']').to_string())
        else {
            continue;
        };
        let yes = q.allowed.unwrap_or_else(|| {
            q.answer
                .as_deref()
                .is_some_and(|answer| answer.eq_ignore_ascii_case("yes"))
        });
        if yes {
            both.0.push(digest);
        } else {
            both.1.push(digest);
        }
    }
    both
}

/// Whether a finished task waits for the person to say if its rewritten checks may run.
pub(super) fn waits_for_person(run: &Run, task: &str) -> bool {
    run.questions.iter().any(|q| {
        q.answer.is_none()
            && q.task.as_deref() == Some(task)
            && q.text.starts_with(questions::REWRITTEN)
    })
}

fn ask_person(app: &mut App, id: &str, task: &str, rewritten: &Rewritten) -> Result<(), String> {
    let run = run_of(app, id).ok_or("This work has ended.")?;
    let text = format!(
        "{} task {task}? It changes {}. [{}]",
        questions::REWRITTEN,
        rewritten.files.join(", "),
        rewritten.digest
    );
    let options = ["Yes".to_string(), "No".to_string()];
    let asked = questions::Asked {
        task: Some(task),
        text: &text,
        why: crate::system_words::on(
            "A check runs on your PC with your rights, not with the agent's.",
            "A check runs on your Mac with your rights, not with the agent's.",
        ),
        options: &options,
        for_person: true,
        files: &[],
    };
    let (next, _) = questions::ask(&run, &asked, now_ms())?;
    put(app, next);
    app.status = "A task changed how a check runs. It waits for your yes or no.".into();
    Ok(())
}

fn key(run: &str, task: &str) -> (String, String) {
    (run.to_string(), task.to_string())
}

pub(super) fn inspect(app: &mut App, id: &str, task: &str) -> Task<Msg> {
    let Some(run) = run_of(app, id) else {
        return Task::none();
    };
    let Some(held) = run.task(task) else {
        return Task::none();
    };
    let (Some(worktree), Some(branch)) = (held.worktree.clone(), held.branch.clone()) else {
        return Task::none();
    };
    if !app.orchestrator.engine.jobs.insert(key(id, task)) {
        return Task::none();
    }
    let (agreed, refused) = answered(&run);
    let input = Look {
        agreed,
        refused,
        project: run.project.clone(),
        worktree,
        branch,
        run_branch: run.branch.clone(),
        may_change: held.may_change.clone(),
        checks: run.checks.clone(),
        saved: app.settings.run_commands.clone(),
        message: held.title.clone(),
    };
    let (id, task) = (id.to_string(), task.to_string());
    crate::work::perform(async move { look(&input) }, move |result| {
        Msg::Orchestrator(OrchestratorMsg::Inspected(id.clone(), task.clone(), result))
    })
}

/// Whether the task still waits for the outcome of a job; the person may have stopped it meanwhile.
fn still_checking(app: &App, id: &str, task: &str) -> bool {
    app.orchestrator.run(id).is_some_and(|run| {
        run.is_open()
            && run
                .task(task)
                .is_some_and(|t| t.state == TaskState::Checking)
    })
}

pub(super) fn inspected(
    app: &mut App,
    id: &str,
    task: &str,
    result: Result<Inspected, String>,
) -> Task<Msg> {
    app.orchestrator.engine.jobs.remove(&key(id, task));
    if !still_checking(app, id, task) {
        return Task::none();
    }
    let looked = match result {
        Ok(looked) => looked,
        Err(error) => return fail_round(app, id, task, &error),
    };
    change(app, id, |run| {
        flow::checked(run, task, &looked.checks, &looked.changed)
    });
    if let Some(rewritten) = &looked.rewritten {
        return match ask_person(app, id, task, rewritten) {
            Ok(()) => Task::none(),
            Err(error) => fail_round(app, id, task, &error),
        };
    }
    // Resting is not finishing: a task that changed nothing and never said it was done did not do it.
    let silent = run_of(app, id).is_some_and(|run| {
        run.task(task)
            .is_some_and(|t| t.summary.as_deref() == Some(flow::UNREPORTED))
    });
    if silent && looked.changed.is_empty() {
        let why = "Nothing was changed. Do the task, or say why with `ask`.";
        change(app, id, |run| {
            flow::checked(run, task, &[failed("Work", why.to_string())], &[])
        });
        return fail_round(app, id, task, why);
    }
    if !looked.passed() {
        return fail_round(app, id, task, &prompts::failures(&looked.checks));
    }
    if factory::try_it(app, id, task) {
        return Task::none();
    }
    let files = looked.changed.join(", ");
    let words = format!(
        "The task {task} is finished and passed its checks. Files changed: {files}. Look at it in its worktree, then \
         call task_accept."
    );
    if app.settings.orchestrator.tool_on("task_accept") && tell(app, id, None, &words) {
        let until = Instant::now() + REVIEW_WAIT;
        app.orchestrator.engine.reviews.insert(key(id, task), until);
        return Task::none();
    }
    integrate(app, id, task)
}

fn place(app: &App, id: &str, task: &str) -> Option<(TaskPlace, String)> {
    let run = app.orchestrator.run(id)?;
    let held = run.task(task)?;
    let place = TaskPlace {
        project: run.project.clone(),
        collect: launch::collect_folder(app, id)?,
        run_branch: run.branch.clone(),
        task: task.to_string(),
        held: Some((held.worktree.clone()?, held.branch.clone()?)),
    };
    Some((place, held.title.clone()))
}

pub(super) fn integrate(app: &mut App, id: &str, task: &str) -> Task<Msg> {
    app.orchestrator.engine.reviews.remove(&key(id, task));
    let Some((place, title)) = place(app, id, task) else {
        return Task::none();
    };
    if !app.orchestrator.engine.jobs.insert(key(id, task)) {
        return Task::none();
    }
    let (id, task) = (id.to_string(), task.to_string());
    crate::work::perform(async move { git::merge(&place, &title) }, move |result| {
        Msg::Orchestrator(OrchestratorMsg::Merged(id.clone(), task.clone(), result))
    })
}

pub(super) fn merged(
    app: &mut App,
    id: &str,
    task: &str,
    result: Result<Merged, String>,
) -> Task<Msg> {
    app.orchestrator.engine.jobs.remove(&key(id, task));
    if !still_checking(app, id, task) {
        return Task::none();
    }
    match result {
        Ok(Merged::Yes) => {
            let before = run_of(app, id);
            factory::mended(app, id, task);
            change(app, id, |run| flow::done(run, task, now_ms()));
            app.orchestrator.engine.watches.remove(&key(id, task));
            end_session(app, id, Some(task));
            let finished = run_of(app, id).is_some_and(|run| !run.is_open());
            if !finished {
                tell(
                    app,
                    id,
                    None,
                    &format!("The task {task} is done and merged."),
                );
            }
            if let Some(before) = before {
                factory::moved(app, &before);
            }
            advance(app, id)
        }
        Ok(Merged::Conflict(files)) => {
            let why = format!(
                "Your work conflicts with work already merged, in {}. The other work was merged into your worktree: \
                 resolve the conflict markers in those files and keep both changes. Do not abort the merge.",
                files.join(", ")
            );
            change(app, id, |run| {
                let check = failed("Merge", why.clone());
                let changed = run
                    .task(task)
                    .map(|t| t.changed.clone())
                    .unwrap_or_default();
                flow::checked(run, task, &[check], &changed)
            });
            fail_round(app, id, task, &why)
        }
        Err(error) => {
            change(app, id, |run| flow::stopped(run, task, &error, now_ms()));
            tell(
                app,
                id,
                None,
                &format!("The task {task} could not be merged: {error}"),
            );
            app.status = error;
            Task::none()
        }
    }
}

/// A round did not pass: back to the same agent, then to the hard one, then the person is told.
pub(super) fn fail_round(app: &mut App, id: &str, task: &str, why: &str) -> Task<Msg> {
    let Some(run) = run_of(app, id) else {
        return Task::none();
    };
    let (next_run, next) = flow::failed_round(&run, task, now_ms());
    app.orchestrator.engine.watches.remove(&key(id, task));
    app.orchestrator.engine.reviews.remove(&key(id, task));
    factory::forget(app, id, task);
    put(app, next_run);
    match next {
        Next::SameAgain => {
            if open_session(app, id, Some(task)).is_some() {
                tell(app, id, Some(task), &prompts::back(why));
                Task::none()
            } else {
                launch::start_task(app, id, task, Some(why.to_string()))
            }
        }
        Next::Harder => {
            end_session(app, id, Some(task));
            launch::start_task(app, id, task, Some(why.to_string()))
        }
        Next::GiveUp => {
            let title = run
                .task(task)
                .map_or(task, |t| t.title.as_str())
                .to_string();
            app.status = format!("\"{title}\" failed after three tries. It waits for you.");
            tell(
                app,
                id,
                None,
                &format!("The task {task} failed after three tries and now waits for the person. Its last failure:\n{why}"),
            );
            advance(app, id)
        }
    }
}
