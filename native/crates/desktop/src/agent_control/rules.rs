//! The limits on what one agent may make Dawsha do: how often, how many panes, and which screens it may read unasked.

use super::args::Refused;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(60);
const MAX_AGENT_PANES: usize = 8;
const MAX_AGENT_DEPTH: usize = 2;

/// The kind of action a rate limit counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bucket {
    Start,
    Prompt,
    Other,
}

impl Bucket {
    fn most(self) -> usize {
        match self {
            Bucket::Start => 5,
            Bucket::Prompt => 30,
            Bucket::Other => 240,
        }
    }
}

/// A sliding window per caller pane and kind of action. Refused calls are not counted.
#[derive(Debug, Default)]
pub struct RateLimiter {
    hits: HashMap<(String, Bucket), Vec<Instant>>,
}

impl RateLimiter {
    /// Takes one allowance, or says how long until there is one.
    pub fn take(&mut self, caller: &str, bucket: Bucket, now: Instant) -> Result<(), Duration> {
        let recent = self.hits.entry((caller.to_string(), bucket)).or_default();
        recent.retain(|at| now.saturating_duration_since(*at) < WINDOW);
        if recent.len() >= bucket.most() {
            let oldest = recent.first().copied().unwrap_or(now);
            return Err(WINDOW.saturating_sub(now.saturating_duration_since(oldest)));
        }
        recent.push(now);
        Ok(())
    }

    /// A pane that closed no longer counts.
    pub fn forget(&mut self, caller: &str) {
        self.hits.retain(|(id, _), _| id != caller);
    }
}

/// Whether another agent-opened pane may be opened by `caller`: at most 8 live ones, chains at most 2 deep.
/// `panes` is every live pane with the pane that opened it.
pub fn open_limit(panes: &[(String, Option<String>)], caller: &str) -> Option<Refused> {
    let opener = |id: &str| {
        panes
            .iter()
            .find(|(pane, _)| pane == id)
            .and_then(|(_, by)| by.as_deref())
    };
    let mut depth = 0;
    let mut at = opener(caller);
    while let Some(parent) = at.filter(|_| depth <= MAX_AGENT_DEPTH) {
        depth += 1;
        at = opener(parent);
    }
    if depth + 1 > MAX_AGENT_DEPTH {
        return Some(Refused {
            code: "agent_depth",
            message: format!("Agents can open panes at most {MAX_AGENT_DEPTH} levels deep. Ask the person to open this one."),
        });
    }
    (panes.iter().filter(|(_, by)| by.is_some()).count() >= MAX_AGENT_PANES).then(|| Refused {
        code: "agent_limit",
        message: format!("{MAX_AGENT_PANES} panes opened by agents are already open. Close one first, or ask the person."),
    })
}

/// What decides whether a screen may be read unasked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub id: String,
    pub project: Option<String>,
    pub opened_by: Option<String>,
}

/// A session may read a pane it opened, or one in its own project.
pub fn can_read_without_asking(caller: &Scope, target: &Scope) -> bool {
    target.opened_by.as_deref() == Some(caller.id.as_str())
        || (caller.project.is_some() && caller.project == target.project)
}

fn normal(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// The deepest project folder that holds `folder`.
pub fn project_for_folder<'a>(projects: &'a [String], folder: &str) -> Option<&'a str> {
    let target = normal(folder);
    projects
        .iter()
        .filter(|project| {
            let root = normal(project);
            target == root || target.starts_with(&format!("{root}/"))
        })
        .max_by_key(|project| normal(project).len())
        .map(String::as_str)
}
