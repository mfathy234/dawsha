//! The rules between the New mission form's steps, as the Dawsha 1 wizard has them: reading the repositories, drafting the
//! tasks, and what each step must hold before the next one opens.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dawsha_core::local_path::is_local;
use dawsha_missions::inventory::{read_inventory, ProjectRef};
use dawsha_missions::limits::{js_len, TEXT_CHARS};
use dawsha_missions::planning::{analyze, plan_impact, scope_of, screen_text, source_text};
use dawsha_missions::view::MissionView;
use dawsha_missions::workers::{resolve_workers, worker_preset};
use dawsha_missions::{allowed_path, validate_plan, MissionTask, Plan, Worker};

use super::wizard::{first_line, Inspected, WizardState};
use crate::recent;

/// What a task says when the Milestones step cannot be left.
const INCOMPLETE: &str =
    "Provide a description, milestone, repository, relative paths and acceptance tests for this task.";
/// The most tasks a plan holds.
const MOST_TASKS: usize = 250;

/// Splits a field of paths or ids on lines and commas.
pub fn split(text: &str) -> Vec<String> {
    text.split(['\n', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Splits a field with one entry per line.
pub fn lines(text: &str) -> Vec<String> {
    text.split('\n')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Adds imported text under what is already there, within the planner's size limits.
pub fn append_source(source: &str, text: &str) -> Result<String, String> {
    let joined = [source, text]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    source_text(&joined)
}

/// The unfinished tasks of a saved mission as text the importer reads whole.
pub fn unfinished_markdown(mission: &MissionView) -> (usize, String) {
    let remaining: Vec<&MissionTask> = mission
        .plan
        .tasks
        .iter()
        .enumerate()
        .filter(|(i, _)| mission.tasks.get(*i).is_none_or(|t| t.state != "done"))
        .map(|(_, task)| task)
        .collect();
    let text = remaining
        .iter()
        .map(|task| task_markdown(task))
        .collect::<Vec<_>>()
        .join("\n\n");
    (remaining.len(), text)
}

fn task_markdown(task: &MissionTask) -> String {
    let mut out = vec![
        format!("# {}", task.milestone),
        format!("- {}", task.title.replace('\n', "\n  ")),
    ];
    for (label, values) in [("Files", &task.paths), ("Acceptance", &task.tests)] {
        if values.is_empty() {
            continue;
        }
        out.push(format!("  {label}:"));
        out.extend(values.iter().map(|v| format!("  - {v}")));
    }
    out.join("\n")
}

/// What the Repositories step checks before it reads anything.
pub fn check_selection(state: &WizardState, recent: &[String]) -> Result<(), String> {
    if state.selected.is_empty() || state.selected.len() > 10 {
        return Err("Choose one to ten repositories.".into());
    }
    if state.selected.iter().any(|f| !recent.contains(f)) {
        return Err("Choose a registered project.".into());
    }
    screen_text(&state.plan.constraints).map(|_| ())
}

/// Reads one chosen folder. A network or device path from saved data is refused before any file call.
pub fn read_repository(folder: &str) -> Result<dawsha_missions::planning::Inventory, String> {
    if !is_local(Path::new(folder)) {
        return Err(crate::system_words::on(
            "Choose a repository on this PC.",
            "Choose a repository on this Mac.",
        )
        .into());
    }
    let project = ProjectRef {
        id: folder.to_string(),
        folder: PathBuf::from(folder),
    };
    read_inventory(std::slice::from_ref(&project), folder)
}

/// Reads the chosen repositories and drafts the tasks when the text or a repository head changed. Runs off the window's
/// thread.
pub fn inspect(
    selected: &[String],
    source: &str,
    previous: &str,
    editing: bool,
) -> Result<Inspected, String> {
    let repos = selected
        .iter()
        .map(|folder| read_repository(folder))
        .collect::<Result<Vec<_>, _>>()?;
    for (i, repo) in repos.iter().enumerate() {
        if repos[..i].iter().any(|other| other.root == repo.root) {
            return Err("Select each repository only once.".into());
        }
    }
    let heads: Vec<(&str, &str)> = repos
        .iter()
        .map(|r| (r.root.as_str(), r.head.as_str()))
        .collect();
    let fingerprint = serde_json::to_string(&(source, heads)).map_err(|e| e.to_string())?;
    let draft = (!editing && fingerprint != previous)
        .then(|| analyze(source, &repos))
        .transpose()?;
    Ok(Inspected {
        repos,
        draft,
        fingerprint,
    })
}

/// Puts what was read into the plan and opens the Analysis step.
pub fn apply(state: &mut WizardState, found: Inspected) {
    if let Some(draft) = found.draft {
        state.plan.tasks = draft.tasks;
        state.questions = draft.questions;
        state.plan.title = draft.title;
        add_limits(state, &draft.constraints);
        state.task = 0;
        state.analyzed = found.fingerprint;
    }
    state.repos = found.repos;
    let only = (state.repos.len() == 1).then(|| state.repos[0].root.clone());
    let roots: Vec<String> = state.repos.iter().map(|r| r.root.clone()).collect();
    for task in &mut state.plan.tasks {
        if task.repo.is_empty() {
            if let Some(root) = &only {
                task.repo.clone_from(root);
            }
        }
        if !task.repo.is_empty() && !roots.contains(&task.repo) {
            task.repo.clear();
            task.paths.clear();
            task.tests.clear();
        }
    }
    state.plan.bases = Some(
        state
            .repos
            .iter()
            .map(|r| (r.root.clone(), r.head.clone()))
            .collect::<BTreeMap<_, _>>(),
    );
    if state.plan.workers.is_empty() && state.editing.is_none() {
        state.plan.workers = ["claude-implementer", "claude-reviewer"]
            .into_iter()
            .filter_map(worker)
            .collect();
    }
    state
        .plan
        .workers
        .retain(|w| worker_preset(&w.id, Some(&w.provider)).is_some());
    state.step = 2;
}

/// The plan's worker entry for a preset.
pub fn worker(id: &str) -> Option<Worker> {
    worker_preset(id, None).map(|preset| Worker {
        id: preset.id.into(),
        provider: preset.provider.into(),
        model: Some(preset.model.into()),
    })
}

/// Scope and background from the document travel to the workers as constraints.
fn add_limits(state: &mut WizardState, found: &str) {
    let own = if state.imported_limits.is_empty() {
        state.plan.constraints.clone()
    } else {
        state
            .plan
            .constraints
            .replace(&format!("\n{}", state.imported_limits), "")
    };
    let merged = [own.as_str(), found]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if js_len(&merged) <= TEXT_CHARS {
        state.plan.constraints = merged;
        state.imported_limits = found.to_string();
    } else {
        state.plan.constraints = own;
        state.imported_limits.clear();
        state.questions.push(
            "The document scope is too long to copy. Summarize it in the constraints.".into(),
        );
    }
}

/// Whether a task holds everything a worker needs.
pub fn complete(state: &WizardState, task: &MissionTask) -> bool {
    !task.tests.is_empty()
        && !task.paths.is_empty()
        && task.paths.iter().all(|p| allowed_path(p))
        && !task.title.trim().is_empty()
        && !task.milestone.trim().is_empty()
        && state.repos.iter().any(|r| r.root == task.repo)
}

/// Every task is complete, or the first one that is not is shown with what it lacks.
pub fn check_tasks(state: &mut WizardState) -> Result<(), String> {
    let invalid = state
        .plan
        .tasks
        .iter()
        .position(|task| !complete(state, task));
    match invalid {
        Some(index) => {
            state.task = index;
            Err(INCOMPLETE.into())
        }
        None => Ok(()),
    }
}

/// Two workers, a primary provider that can both do and review, and a plan that passes every limit.
pub fn check_workers(plan: &Plan) -> Result<(), String> {
    if plan.workers.len() < 2 {
        return Err("Choose at least two workers for independent review.".into());
    }
    let primary = &plan.workers[0].provider;
    let same = plan
        .workers
        .iter()
        .filter(|w| &w.provider == primary)
        .count();
    let allow = plan.allow_switch == Some(true);
    if !allow && same < 2 {
        return Err(
            "Choose two workers from your primary provider or allow provider switching.".into(),
        );
    }
    resolve_workers(&plan.workers, allow)?;
    validate_plan(plan)?;
    screen_text(&serde_json::to_string(plan).map_err(|e| e.to_string())?).map(|_| ())
}

/// A new empty task beside the one shown, with the next free id.
pub fn add_task(state: &mut WizardState) -> Result<(), String> {
    if state.plan.tasks.len() >= MOST_TASKS {
        return Err("Split this mission into smaller plans.".into());
    }
    let mut n = state.plan.tasks.len() + 1;
    while state.plan.tasks.iter().any(|t| t.id == format!("t{n}")) {
        n += 1;
    }
    let (milestone, repo) = state
        .current_task()
        .map(|t| (t.milestone.clone(), t.repo.clone()))
        .unwrap_or_default();
    state.plan.tasks.push(MissionTask {
        id: format!("t{n}"),
        title: String::new(),
        milestone,
        repo,
        needs: Vec::new(),
        paths: Vec::new(),
        tests: Vec::new(),
        minutes: 30,
        quota: 5,
        verify_command: None,
    });
    state.task = state.plan.tasks.len() - 1;
    Ok(())
}

/// The name of the task that would be removed, or why it cannot be.
pub fn removable(state: &WizardState) -> Result<(String, String), String> {
    let task = state.current_task().ok_or("Choose a task.")?;
    if state.plan.tasks.len() < 2 {
        return Err("A mission needs at least one task.".into());
    }
    if state.plan.tasks.iter().any(|t| t.needs.contains(&task.id)) {
        return Err("Remove dependent links before removing this task.".into());
    }
    let name = first_line(&task.title);
    let name = if name.is_empty() { &task.id } else { name };
    Ok((task.id.clone(), name.to_string()))
}

/// The finished work that saving the edited plan sends back to the queue, by task name.
pub fn lost_work(existing: &MissionView, plan: &Plan) -> Vec<String> {
    let reset = plan_impact(&scope_of(&existing.plan), &scope_of(plan));
    existing
        .plan
        .tasks
        .iter()
        .enumerate()
        .filter(|(i, task)| {
            reset.contains(&task.id)
                && existing
                    .tasks
                    .get(*i)
                    .is_some_and(|t| t.checkpoint.is_some() || t.state == "done")
        })
        .map(|(_, task)| {
            let name = first_line(&task.title);
            if name.is_empty() {
                task.id.clone()
            } else {
                name.to_string()
            }
        })
        .collect()
}

/// The name a repository is shown by: its recent folder's own name, else its root.
pub fn repo_name(state: &WizardState, root: &str) -> String {
    let at = state.repos.iter().position(|r| r.root == root);
    at.and_then(|i| state.selected.get(i))
        .map_or_else(|| root.to_string(), |folder| recent::label(folder))
}
