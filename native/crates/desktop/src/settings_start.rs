//! How sessions start: each agent's full access and the session presets, under the names Dawsha 1 saves them with.

use crate::pane::Kind;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

pub const PRESET_NAME_MAX: usize = 40;
pub const PRESET_PROMPT_MAX: usize = 8000;
pub const MAX_PRESETS: usize = 50;

/// The agents that may start without their permission questions. Every one is off until the person turns it on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FullAccess {
    pub claude: bool,
    pub codex: bool,
    pub agy: bool,
}

impl FullAccess {
    pub fn on(&self, kind: Kind) -> bool {
        match kind {
            Kind::Claude => self.claude,
            Kind::Codex => self.codex,
            Kind::Antigravity => self.agy,
            Kind::Shell => false,
        }
    }

    pub fn set(&mut self, kind: Kind, on: bool) {
        match kind {
            Kind::Claude => self.claude = on,
            Kind::Codex => self.codex = on,
            Kind::Antigravity => self.agy = on,
            Kind::Shell => {}
        }
    }
}

/// The flag that skips the agent's approval prompts.
pub fn full_access_flag(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Claude | Kind::Antigravity => Some("--dangerously-skip-permissions"),
        Kind::Codex => Some("--dangerously-bypass-approvals-and-sandbox"),
        Kind::Shell => None,
    }
}

/// Adds the flag where Dawsha 1 puts it: after Codex's resume words, before the others'.
pub fn add_full_access(args: &mut Vec<String>, kind: Kind, access: FullAccess) {
    let Some(flag) = full_access_flag(kind).filter(|_| access.on(kind)) else {
        return;
    };
    if kind == Kind::Codex {
        args.push(flag.into());
    } else {
        args.insert(0, flag.into());
    }
}

/// A kind of session kept under a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionPreset {
    pub id: String,
    pub name: String,
    pub agent: Kind,
    pub project_id: String,
    pub worktree: bool,
    pub prompt: String,
}

pub fn agent_id(kind: Kind) -> &'static str {
    kind.agent().unwrap_or("shell")
}

pub fn agent_of(id: &str) -> Option<Kind> {
    Some(match id {
        "claude" => Kind::Claude,
        "codex" => Kind::Codex,
        "agy" => Kind::Antigravity,
        "shell" => Kind::Shell,
        _ => return None,
    })
}

/// What is wrong with a preset's name, in words for the person typing it. `except` is the preset renamed.
pub fn preset_name_problem(
    name: &str,
    presets: &[SessionPreset],
    except: Option<&str>,
) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some("Enter a name for the preset.".into());
    }
    if name.chars().count() > PRESET_NAME_MAX {
        return Some(format!("Keep the name to {PRESET_NAME_MAX} characters."));
    }
    let key = name.to_lowercase();
    presets
        .iter()
        .any(|p| Some(p.id.as_str()) != except && p.name.to_lowercase() == key)
        .then(|| "A preset with that name already exists.".into())
}

/// "Claude in Dawsha, new worktree, first prompt".
pub fn preset_summary(preset: &SessionPreset, project: Option<&str>) -> String {
    let place = project.map_or_else(
        || "in a missing project".to_string(),
        |name| format!("in {name}"),
    );
    let mut parts = vec![format!("{} {place}", preset.agent.label())];
    if preset.worktree {
        parts.push("new worktree".into());
    }
    if !preset.prompt.trim().is_empty() {
        parts.push("first prompt".into());
    }
    parts.join(", ")
}

fn preset(value: &Value) -> Option<SessionPreset> {
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let id = text("id").filter(|id| !id.is_empty())?;
    let name: String = text("name")?.trim().chars().take(PRESET_NAME_MAX).collect();
    let project = text("projectId").filter(|id| !id.is_empty())?;
    (!name.is_empty()).then_some(())?;
    Some(SessionPreset {
        id: id.into(),
        name,
        agent: agent_of(text("agent")?)?,
        project_id: project.into(),
        worktree: value.get("worktree").and_then(Value::as_bool) == Some(true),
        prompt: text("prompt")
            .unwrap_or_default()
            .chars()
            .take(PRESET_PROMPT_MAX)
            .collect(),
    })
}

/// Full access is on only where the file says `true`.
pub(crate) fn parse(obj: &Map<String, Value>) -> (FullAccess, Vec<SessionPreset>) {
    let on = |key: &str| {
        obj.get("fullAccess")
            .and_then(|v| v.get(key))
            .and_then(Value::as_bool)
            == Some(true)
    };
    let access = FullAccess {
        claude: on("claude"),
        codex: on("codex"),
        agy: on("agy"),
    };
    let mut ids = BTreeSet::new();
    let presets = obj
        .get("presets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(preset)
        .filter(|p| ids.insert(p.id.clone()))
        .take(MAX_PRESETS)
        .collect();
    (access, presets)
}

pub(crate) fn write(access: FullAccess, presets: &[SessionPreset], obj: &mut Map<String, Value>) {
    obj.insert(
        "fullAccess".into(),
        json!({ "claude": access.claude, "codex": access.codex, "agy": access.agy }),
    );
    let list = presets
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "agent": agent_id(p.agent),
                "projectId": p.project_id,
                "worktree": p.worktree,
                "prompt": p.prompt,
            })
        })
        .collect();
    obj.insert("presets".into(), Value::Array(list));
}
