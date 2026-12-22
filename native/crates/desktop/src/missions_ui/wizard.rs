//! The New mission form's rules: what the form must hold before a draft is made, the workers an agent brings, and the plan the
//! planner's analysis turns into.

use std::collections::BTreeMap;
use std::path::PathBuf;

use dawsha_missions::inventory::{read_inventory, ProjectRef};
use dawsha_missions::planning::Analysis;
use dawsha_missions::planning::{analyze, source_text};
use dawsha_missions::workers::{Role, MISSION_WORKERS};
use dawsha_missions::{Autonomy, Plan, Worker, AGENTS};

/// The constraints a new plan starts with, as the Electron wizard writes them.
pub const DEFAULT_CONSTRAINTS: &str =
    "Change only the listed files. Preserve existing behavior outside the goal.";
/// The quota reserve a new plan keeps, in percent.
pub const DEFAULT_RESERVE: i64 = 20;
/// The retries a new plan allows per task.
pub const DEFAULT_RETRIES: i64 = 1;

/// What the person has typed into the New mission form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizardDraft {
    /// The goal, as plain text.
    pub goal: String,
    /// The repository the work happens in: one of the recent folders.
    pub folder: Option<String>,
    /// Repositories selected for analysis, in the order the person selected them.
    pub repositories: Vec<String>,
    /// The provider whose workers do the work and review it.
    pub agent: String,
    /// How many workers run at once.
    pub cap: i64,
}

impl Default for WizardDraft {
    fn default() -> Self {
        WizardDraft {
            goal: String::new(),
            folder: None,
            repositories: Vec::new(),
            agent: AGENTS[0].into(),
            cap: 1,
        }
    }
}

/// Reads and analyzes the selected recent repositories without creating or changing a saved mission.
pub fn inspect_repositories(draft: &WizardDraft, recent: &[String]) -> Result<Analysis, String> {
    let selected = if draft.repositories.is_empty() {
        draft.folder.iter().cloned().collect::<Vec<_>>()
    } else {
        draft.repositories.clone()
    };
    if selected.is_empty() || selected.len() > 10 {
        return Err("Choose one to ten repositories.".into());
    }
    let mut unique = Vec::new();
    let mut inventories = Vec::new();
    for folder in selected {
        if !recent.iter().any(|candidate| candidate == &folder) || unique.contains(&folder) {
            return Err("Choose each repository from the recent folders only once.".into());
        }
        unique.push(folder.clone());
        let project = ProjectRef {
            id: folder.clone(),
            folder: PathBuf::from(&folder),
        };
        inventories.push(read_inventory(&[project], &folder)?);
    }
    let source = source_text(&draft.goal)?;
    analyze(&source, &inventories)
}

/// The two workers an agent brings: its implementer, then its reviewer, with the models the presets fix.
pub fn agent_workers(agent: &str) -> Result<Vec<Worker>, String> {
    if !AGENTS.contains(&agent) {
        return Err("Choose Claude, Codex or Antigravity.".into());
    }
    let mut workers = Vec::new();
    for role in [Role::Implement, Role::Review] {
        let preset = MISSION_WORKERS
            .iter()
            .find(|p| p.provider == agent && p.role == role)
            .ok_or_else(|| "Choose Claude, Codex or Antigravity.".to_string())?;
        workers.push(Worker {
            id: preset.id.into(),
            provider: preset.provider.into(),
            model: Some(preset.model.into()),
        });
    }
    Ok(workers)
}

/// Checks the form before anything is read: a goal, a recent folder, a known agent and a worker count the agent can fill.
pub fn validate(draft: &WizardDraft, recent: &[String]) -> Result<(), String> {
    if draft.goal.trim().is_empty() {
        return Err("Describe the goal first.".into());
    }
    let repositories = if draft.repositories.is_empty() {
        draft.folder.iter().cloned().collect::<Vec<_>>()
    } else {
        draft.repositories.clone()
    };
    if repositories.is_empty() {
        return Err("Choose a repository from the recent folders.".into());
    }
    if repositories.len() > 10 {
        return Err("Choose one to ten repositories.".into());
    }
    if repositories.iter().any(|folder| !recent.contains(folder)) {
        return Err(if repositories.len() == 1 {
            "Choose a repository from the recent folders.".into()
        } else {
            "Choose repositories from the recent folders.".into()
        });
    }
    if repositories
        .iter()
        .enumerate()
        .any(|(index, folder)| repositories[..index].contains(folder))
    {
        return Err("Choose each repository only once.".into());
    }
    let workers = agent_workers(&draft.agent)?;
    let most = i64::try_from(workers.len()).unwrap_or(i64::MAX);
    if draft.cap < 1 || draft.cap > most {
        return Err(format!("Choose between 1 and {most} concurrent jobs."));
    }
    Ok(())
}

/// The plan a draft becomes: the analysis' tasks and title, the repository's base commit, the workers and the defaults.
pub fn plan_for(
    analysis: Analysis,
    root: &str,
    head: &str,
    workers: Vec<Worker>,
    cap: i64,
) -> Plan {
    let constraints = [DEFAULT_CONSTRAINTS, analysis.constraints.as_str()]
        .into_iter()
        .filter(|c| !c.is_empty())
        .collect::<Vec<&str>>()
        .join("\n");
    Plan {
        bases: Some(BTreeMap::from([(root.to_string(), head.to_string())])),
        title: analysis.title,
        constraints,
        tasks: analysis.tasks,
        workers,
        reserve: DEFAULT_RESERVE,
        retries: DEFAULT_RETRIES,
        parallel: cap,
        autonomy: Autonomy::Step,
        allow_switch: Some(false),
    }
}
