//! What the person decided about the Orchestrator's inbox and about `dawsha-factory`, the server that lets a session of
//! their own look at it. The server is off in every project until they turn it on there.

use crate::inbox_items::Source;
use dawsha_cli::factory_mcp::TOOLS;
use dawsha_orchestrator::rules::key;
use serde_json::{json, Value};

const PROJECTS_MAX: usize = 500;

/// Which sources the inbox collects. What agents add is always listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboxSources {
    pub broken: bool,
    pub reviews: bool,
    pub stories: bool,
    pub notes: bool,
}

impl Default for InboxSources {
    fn default() -> Self {
        Self {
            broken: true,
            reviews: true,
            stories: true,
            notes: true,
        }
    }
}

impl InboxSources {
    pub fn on(self, source: Source) -> bool {
        match source {
            Source::Broken => self.broken,
            Source::Review => self.reviews,
            Source::Story => self.stories,
            Source::Note => self.notes,
            Source::Agent => true,
        }
    }

    #[must_use]
    pub fn with(self, source: Source, on: bool) -> Self {
        let mut next = self;
        match source {
            Source::Broken => next.broken = on,
            Source::Review => next.reviews = on,
            Source::Story => next.stories = on,
            Source::Note => next.notes = on,
            Source::Agent => {}
        }
        next
    }

    /// A source the file says nothing about is on.
    pub(crate) fn parse(value: &Value) -> Self {
        let on = |name: &str| value.get(name).is_none_or(|v| v.as_bool() == Some(true));
        Self {
            broken: on("broken"),
            reviews: on("reviews"),
            stories: on("stories"),
            notes: on("notes"),
        }
    }

    pub(crate) fn to_json(self) -> Value {
        json!({
            "broken": self.broken,
            "reviews": self.reviews,
            "stories": self.stories,
            "notes": self.notes
        })
    }
}

/// Where `dawsha-factory` is on, and its tools that are off, one bit each in the order of `factory_mcp::TOOLS`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FactoryTools {
    projects: Vec<String>,
    off: u8,
}

const BITS: u8 = (1 << TOOLS.len()) - 1;

impl FactoryTools {
    pub fn is_on(&self, project: &str) -> bool {
        let wanted = key(project);
        self.projects.contains(&wanted)
    }

    #[must_use]
    pub fn with_project(&self, project: &str, on: bool) -> Self {
        let wanted = key(project);
        let others = self
            .projects
            .iter()
            .filter(|held| **held != wanted)
            .cloned();
        Self {
            projects: others
                .chain(on.then(|| wanted.clone()))
                .take(PROJECTS_MAX)
                .collect(),
            off: self.off,
        }
    }

    pub fn tool(&self, tool: usize) -> bool {
        tool < TOOLS.len() && self.off & (1 << tool) == 0
    }

    pub fn any_tool(&self) -> bool {
        self.off & BITS != BITS
    }

    #[must_use]
    pub fn with_tool(&self, tool: usize, on: bool) -> Self {
        let bit = 1u8.checked_shl(tool as u32).unwrap_or(0) & BITS;
        Self {
            projects: self.projects.clone(),
            off: if on { self.off & !bit } else { self.off | bit },
        }
    }

    /// Anything damaged reads as off.
    pub(crate) fn parse(value: &Value) -> Self {
        let names = |field: &str| {
            value
                .get(field)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
        };
        let off = match value.get("off") {
            Some(Value::Array(_)) => TOOLS
                .iter()
                .enumerate()
                .filter(|(_, tool)| names("off").any(|name| name == **tool))
                .fold(0, |bits, (at, _)| bits | (1 << at)),
            _ => BITS,
        };
        Self {
            projects: names("projects")
                .filter(|name| !name.is_empty())
                .take(PROJECTS_MAX)
                .map(str::to_owned)
                .collect(),
            off,
        }
    }

    pub(crate) fn to_json(&self) -> Value {
        let off: Vec<&str> = (0..TOOLS.len())
            .filter(|tool| !self.tool(*tool))
            .map(|tool| TOOLS[tool])
            .collect();
        json!({ "projects": self.projects, "off": off })
    }
}
