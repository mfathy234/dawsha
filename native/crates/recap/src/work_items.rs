//! The work items of the report: one per indexed session, counted under the project its worktree belongs to.

use crate::work_dashboard::{classify_work, ticket_from_branch, WorkItem};
use crate::work_worktrees::{group_worktree_projects, ProjectGroup, WorkProject};
use dawsha_agents::scan::Agent;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// A session from the session index, with the activity read for it.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkSession {
    pub agent: Agent,
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub started_at: i64,
    pub modified_at: i64,
    pub last_activity_at: Option<i64>,
    pub work_branch: Option<String>,
    /// Active spans read from the transcript; without them the whole start-to-end span counts.
    pub active_spans: Option<Vec<(i64, i64)>>,
    /// The transcript the spans come from, when the report should read them.
    pub source_path: Option<PathBuf>,
}

impl WorkSession {
    /// The session's identity across agents, as the report's item ids use it.
    pub fn key(&self) -> String {
        format!("{}:{}", agent_key(self.agent), self.id)
    }

    /// When the session last did something, or when its transcript last changed.
    pub fn ended_at(&self) -> i64 {
        self.last_activity_at.unwrap_or(self.modified_at)
    }
}

/// The lower-case agent name the report and item ids use.
pub fn agent_key(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Agy => "agy",
    }
}

/// One work item per distinct session of a configured project. Sessions in a git worktree count under the project
/// whose checkout it is, and `commits` gives the subjects of the user's commits on the session's branch in its window.
pub fn session_work_items(
    sessions: &[WorkSession],
    projects: &[WorkProject],
    commits: impl Fn(&str, Option<&str>, i64, i64) -> Vec<String>,
    main_of: impl Fn(&str) -> Option<String>,
) -> Vec<WorkItem> {
    let by_id: HashMap<&str, &WorkProject> = projects
        .iter()
        .map(|project| (project.id.as_str(), project))
        .collect();
    let groups = group_worktree_projects(projects, main_of);
    let mut seen: HashSet<String> = HashSet::new();
    let mut items = Vec::new();
    for session in sessions {
        let Some(project) = by_id.get(session.project_id.as_str()).copied() else {
            continue;
        };
        if !seen.insert(session.key()) {
            continue;
        }
        items.push(work_item(session, project, &groups, &by_id, &commits));
    }
    items
}

fn work_item(
    session: &WorkSession,
    project: &WorkProject,
    groups: &HashMap<String, ProjectGroup>,
    by_id: &HashMap<&str, &WorkProject>,
    commits: &impl Fn(&str, Option<&str>, i64, i64) -> Vec<String>,
) -> WorkItem {
    let fallback = ProjectGroup {
        root_id: project.id.clone(),
        worktree: None,
    };
    let group = groups.get(&project.id).unwrap_or(&fallback);
    let root = by_id
        .get(group.root_id.as_str())
        .copied()
        .unwrap_or(project);
    let branch = session.work_branch.as_deref();
    let ended_at = session.ended_at();
    let subjects = commits(&project.folder, branch, session.started_at, ended_at);
    let subject_refs: Vec<&str> = subjects.iter().map(String::as_str).collect();
    WorkItem {
        id: session.key(),
        title: session.title.clone(),
        project_id: root.id.clone(),
        project: root.name.clone(),
        worktree: group.worktree.clone(),
        kind: classify_work(branch, &subject_refs),
        agent: session.agent,
        branch: session.work_branch.clone(),
        ticket: ticket_from_branch(branch),
        started_at: session.started_at,
        ended_at,
        spans: session.active_spans.clone(),
    }
}
