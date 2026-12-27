//! What the person decided about Knowledge: which projects have it off, who may read whom, and which agents get it.
//! Projects are named by the key of their main checkout.

use crate::pane::Kind;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const PROJECTS_MAX: usize = 500;
/// How many facts one session may suggest; 0 is no limit.
pub const PER_SESSION: [u16; 4] = [5, 15, 30, 0];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeSettings {
    /// Projects with Knowledge off; every other project has it on.
    pub off: Vec<String>,
    /// For each project, the other projects that may read its kept facts.
    pub readers: BTreeMap<String, Vec<String>>,
    /// Whether sessions get the facts when they start, or only search them.
    pub give_at_start: bool,
    pub claude: bool,
    pub codex: bool,
    /// One of [`PER_SESSION`].
    pub per_session: u16,
}

impl Default for KnowledgeSettings {
    fn default() -> Self {
        Self {
            off: Vec::new(),
            readers: BTreeMap::new(),
            give_at_start: true,
            claude: true,
            codex: true,
            per_session: PER_SESSION[0],
        }
    }
}

fn names(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|name| !name.is_empty())
        .take(PROJECTS_MAX)
        .map(str::to_owned)
        .collect()
}

fn with_name(list: &[String], name: &str, held: bool) -> Vec<String> {
    let others = list.iter().filter(|held| *held != name).cloned();
    others.chain(held.then(|| name.to_owned())).collect()
}

impl KnowledgeSettings {
    pub fn is_on(&self, project: &str) -> bool {
        !self.off.iter().any(|off| off == project)
    }

    pub fn may_read(&self, reader: &str, owner: &str) -> bool {
        self.readers
            .get(owner)
            .is_some_and(|readers| readers.iter().any(|held| held == reader))
    }

    /// The most facts one session may suggest.
    pub fn most(&self) -> usize {
        match self.per_session {
            0 => usize::MAX,
            most => most.into(),
        }
    }

    /// Whether this kind of agent gets Knowledge at all. Antigravity has no way to be given it yet.
    pub fn for_agent(&self, kind: Kind) -> bool {
        match kind {
            Kind::Claude => self.claude,
            Kind::Codex => self.codex,
            Kind::Antigravity | Kind::Shell => false,
        }
    }

    #[must_use]
    pub fn with_project(&self, project: &str, on: bool) -> Self {
        Self {
            off: with_name(&self.off, project, !on),
            ..self.clone()
        }
    }

    #[must_use]
    pub fn with_reader(&self, owner: &str, reader: &str, allowed: bool) -> Self {
        let held = self.readers.get(owner).map_or(&[][..], Vec::as_slice);
        let list = with_name(held, reader, allowed && owner != reader);
        let mut readers = self.readers.clone();
        if list.is_empty() {
            readers.remove(owner);
        } else {
            readers.insert(owner.to_owned(), list);
        }
        Self {
            readers,
            ..self.clone()
        }
    }

    /// A project whose facts were deleted keeps no list of who may read it.
    #[must_use]
    pub fn without_readers_of(&self, owner: &str) -> Self {
        let mut readers = self.readers.clone();
        readers.remove(owner);
        Self {
            readers,
            ..self.clone()
        }
    }

    /// Anything but a plain "true" in a damaged entry reads as off.
    pub(crate) fn parse(value: &Value) -> Self {
        let on = |key: &str| {
            value
                .get(key)
                .map_or(value.is_object(), |held| held.as_bool() == Some(true))
        };
        let readers = value
            .get("readers")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .take(PROJECTS_MAX)
            .map(|(owner, held)| (owner.clone(), names(Some(held))))
            .filter(|(_, held)| !held.is_empty())
            .collect();
        Self {
            off: names(value.get("off")),
            readers,
            give_at_start: on("giveAtStart"),
            claude: on("claude"),
            codex: on("codex"),
            per_session: PER_SESSION
                .into_iter()
                .find(|most| value["perSession"].as_u64() == Some((*most).into()))
                .unwrap_or(PER_SESSION[0]),
        }
    }

    pub(crate) fn to_json(&self) -> Value {
        json!({
            "off": self.off,
            "readers": self.readers,
            "giveAtStart": self.give_at_start,
            "claude": self.claude,
            "codex": self.codex,
            "perSession": self.per_session,
        })
    }
}
