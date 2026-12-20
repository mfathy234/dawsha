//! The session files each agent keeps for the projects, before they are read: which project each belongs to, when it changed and how big it is.

use crate::model::{Project, ResumeQuery, SessionHomes};
use crate::sample::millis;
use dawsha_agents::agy;
use dawsha_agents::claude::project_slug;
use dawsha_agents::codex::{rollout_id, same_folder, thread_names};
use dawsha_agents::scan::{list_files, read_range, Agent};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Codex rollouts read for the newest-first list when no date is asked for.
const MAX_CODEX_FILES: usize = 300;
/// Files of all agents kept for the newest-first list when no date is asked for.
pub const MAX_SCANNED: usize = 400;
/// How much of a Codex rollout is read to find the folder it ran in.
const CODEX_META_BYTES: u64 = 64 * 1024;

/// A session file that may be listed, before it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub agent: Agent,
    /// The session id, when the file name gives it (Claude and Antigravity); Codex reads it from the file.
    pub id: Option<String>,
    pub path: PathBuf,
    pub project_id: String,
    pub modified_at: i64,
    pub size: u64,
}

/// The candidates of a query, newest first, with the projects in scope and the Codex thread names.
#[derive(Debug, Clone, PartialEq)]
pub struct Gathered {
    pub scope: Vec<Project>,
    pub names: HashMap<String, String>,
    pub candidates: Vec<Candidate>,
}

/// The project whose folder is `folder`; when two projects share one, the later one wins.
pub fn project_for<'a>(projects: &'a [Project], folder: &str) -> Option<&'a Project> {
    projects
        .iter()
        .rev()
        .find(|p| same_folder(&p.folder, folder))
}

/// The Antigravity transcript of a conversation.
pub fn agy_transcript(home: &Path, id: &str) -> PathBuf {
    home.join("brain")
        .join(id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl")
}

fn claude_candidates(projects: &[Project], dir: &Path) -> Vec<Candidate> {
    let mut found = Vec::new();
    for project in projects {
        let Ok(entries) = fs::read_dir(dir.join(project_slug(&project.folder))) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Some(id) = dawsha_agents::claude::session_id(&name) else {
                continue;
            };
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() == 0 {
                continue;
            }
            found.push(Candidate {
                agent: Agent::Claude,
                id: Some(id),
                path: entry.path(),
                project_id: project.id.clone(),
                modified_at: meta.modified().map(millis).unwrap_or(0),
                size: meta.len(),
            });
        }
    }
    found
}

fn codex_cwd(path: &Path) -> Option<String> {
    let head = read_range(path, 0, CODEX_META_BYTES).ok()?;
    dawsha_agents::codex::parse_meta(head.lines().next()?).map(|meta| meta.cwd)
}

fn codex_candidates(projects: &[Project], home: &Path, since: Option<i64>) -> Vec<Candidate> {
    let mut files: Vec<(PathBuf, i64, u64)> =
        list_files(&home.join("sessions"), 3, |name| rollout_id(name).is_some())
            .into_iter()
            .map(|(path, modified, size)| (path, millis(modified), size))
            .filter(|(_, modified, _)| since.is_none_or(|s| *modified >= s))
            .collect();
    files.sort_by_key(|(_, modified, _)| std::cmp::Reverse(*modified));
    if since.is_none() {
        files.truncate(MAX_CODEX_FILES);
    }
    files
        .into_iter()
        .filter_map(|(path, modified_at, size)| {
            let project = project_for(projects, &codex_cwd(&path)?)?;
            Some(Candidate {
                agent: Agent::Codex,
                id: None,
                path,
                project_id: project.id.clone(),
                modified_at,
                size,
            })
        })
        .collect()
}

fn agy_candidates(projects: &[Project], home: &Path, since: Option<i64>) -> Vec<Candidate> {
    let Ok(history) = fs::read_to_string(home.join("history.jsonl")) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in agy::parse_history(&history) {
        let Some(project) = project_for(projects, &entry.workspace) else {
            continue;
        };
        let path = agy_transcript(home, &entry.conversation_id);
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        let modified_at = meta.modified().map(millis).unwrap_or(0);
        if meta.len() == 0 || since.is_some_and(|s| modified_at < s) {
            continue;
        }
        found.push(Candidate {
            agent: Agent::Agy,
            id: Some(entry.conversation_id),
            path,
            project_id: project.id.clone(),
            modified_at,
            size: meta.len(),
        });
    }
    found
}

fn wanted(query: &ResumeQuery, agent: Agent) -> bool {
    query.agent.is_none_or(|a| a == agent)
}

/// The candidates for a query, from every agent it asks for, newest first. With a `since` date every candidate
/// since then is kept; without one, the newest `MAX_SCANNED` are.
pub fn gather(
    projects: &[Project],
    query: &ResumeQuery,
    homes: &SessionHomes,
    since: Option<i64>,
) -> Gathered {
    let scope: Vec<Project> = projects
        .iter()
        .filter(|p| query.project_id.as_ref().is_none_or(|id| *id == p.id))
        .cloned()
        .collect();
    let mut candidates = Vec::new();
    if wanted(query, Agent::Claude) {
        candidates.extend(claude_candidates(&scope, &homes.claude_projects));
    }
    if wanted(query, Agent::Codex) {
        candidates.extend(codex_candidates(&scope, &homes.codex, since));
    }
    if wanted(query, Agent::Agy) {
        candidates.extend(agy_candidates(&scope, &homes.agy, since));
    }
    let names = fs::read_to_string(homes.codex.join("session_index.jsonl"))
        .map(|text| thread_names(&text))
        .unwrap_or_default();
    candidates.retain(|c| since.is_none_or(|s| c.modified_at >= s));
    candidates.sort_by_key(|c| std::cmp::Reverse(c.modified_at));
    if since.is_none() {
        candidates.truncate(MAX_SCANNED);
    }
    Gathered {
        scope,
        names,
        candidates,
    }
}
