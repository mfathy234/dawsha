//! The three agents usage is read for, per-agent containers, and the projects whose folders they work in.
use crate::fields::text;
use serde_json::Value;

/// An agent whose session files hold usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Agent {
    Claude,
    Codex,
    Agy,
}

impl Agent {
    /// Every agent, in the order the reports list them.
    pub const ALL: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Agy];

    /// The name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Codex => "Codex",
            Agent::Agy => "Antigravity",
        }
    }

    /// The lower-case id used in the stored usage history.
    pub fn id(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Agy => "agy",
        }
    }
}

/// One value for each agent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PerAgent<T> {
    pub claude: T,
    pub codex: T,
    pub agy: T,
}

impl<T> PerAgent<T> {
    /// The value for `agent`.
    pub fn get(&self, agent: Agent) -> &T {
        match agent {
            Agent::Claude => &self.claude,
            Agent::Codex => &self.codex,
            Agent::Agy => &self.agy,
        }
    }

    /// The value for `agent`, to change in place.
    pub fn get_mut(&mut self, agent: Agent) -> &mut T {
        match agent {
            Agent::Claude => &mut self.claude,
            Agent::Codex => &mut self.codex,
            Agent::Agy => &mut self.agy,
        }
    }
}

/// A project as the usage views know it: its id, its name and the folder it lives in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub folder: String,
}

impl Project {
    /// Reads a project from its JSON form (`id`, `name`, `folder`); None when one of them is missing.
    pub fn from_json(value: &Value) -> Option<Project> {
        Some(Project {
            id: text(value.get("id"))?,
            name: text(value.get("name"))?,
            folder: text(value.get("folder"))?,
        })
    }
}

/// Slashes unified, trailing slashes removed and lower-cased, so folders compare the way Windows paths do.
pub fn normalize_path(value: &str) -> String {
    value
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// The id of the project whose folder is the deepest one that contains `cwd`; None when no project does.
pub fn project_key_for(cwd: Option<&str>, projects: &[Project]) -> Option<String> {
    let target = normalize_path(cwd?);
    let mut best: Option<(&str, usize)> = None;
    for project in projects {
        let folder = normalize_path(&project.folder);
        let inside = target == folder || target.starts_with(&format!("{folder}/"));
        let longer = best.is_none_or(|(_, length)| folder.len() > length);
        if inside && longer {
            best = Some((project.id.as_str(), folder.len()));
        }
    }
    best.map(|(id, _)| id.to_string())
}
