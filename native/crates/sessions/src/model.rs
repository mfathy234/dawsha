//! The types the session index works with: the projects, the query, the homes read and one indexed session.

use dawsha_agents::scan::{agy_home, claude_projects_dir, codex_home, Agent};
use std::path::PathBuf;

/// A project whose sessions are listed: its id, its name and the folder its agents run in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub folder: String,
}

/// The folders the agents keep their sessions in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHomes {
    /// Claude Code's `projects` folder.
    pub claude_projects: PathBuf,
    /// Codex's home folder, with its `sessions` and `session_index.jsonl`.
    pub codex: PathBuf,
    /// Antigravity's home folder, with its `history.jsonl` and `brain` folder.
    pub agy: PathBuf,
}

impl SessionHomes {
    /// The homes from the environment, the same way the agents crate finds them; None when no home folder is known.
    pub fn from_env() -> Option<Self> {
        Some(Self {
            claude_projects: claude_projects_dir()?,
            codex: codex_home()?,
            agy: agy_home()?,
        })
    }
}

/// What the caller asks for: a project, an agent, a text to find, and how many to return.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumeQuery {
    pub project_id: Option<String>,
    pub agent: Option<Agent>,
    pub query: Option<String>,
    pub search_content: bool,
    pub limit: Option<usize>,
}

/// One indexed session: what the resume list and the work report show about it.
#[derive(Debug, Clone, PartialEq)]
pub struct ResumeSession {
    pub agent: Agent,
    pub id: String,
    pub title: String,
    pub project_id: String,
    pub modified_at: i64,
    pub started_at: i64,
    pub last_activity_at: i64,
    /// When the session was active, merged from its activity times; work time is counted from these.
    pub active_spans: Option<Vec<(i64, i64)>>,
    pub work_branch: Option<String>,
    pub message_count: usize,
    pub model: Option<String>,
    pub first_prompt: Option<String>,
    pub last_assistant: Option<String>,
    pub match_excerpt: Option<String>,
    /// `user`, `ai` or `prompt` for Claude sessions; None for the other agents.
    pub name_source: Option<String>,
}

/// A session with the log file it lives in.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSource {
    pub session: ResumeSession,
    pub path: PathBuf,
}

/// The name of an agent as the lists show it.
pub fn agent_name(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude",
        Agent::Codex => "Codex",
        Agent::Agy => "Antigravity",
    }
}
