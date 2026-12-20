//! The worker presets a mission may use (implementers and independent reviewers) and the checks on the models they run.

use crate::model::Worker;

/// Whether a preset writes the change or judges it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Implement,
    Review,
}

/// A worker the person can choose for a mission; the model is fixed by the preset, never by the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub role: Role,
    pub provider: &'static str,
    pub model: &'static str,
    pub instructions: &'static str,
}

const IMPLEMENT: &str = "Make the smallest change that meets every criterion. Touch only the files the task owns, keep existing behavior elsewhere, and say plainly what you changed.";
const REVIEW: &str = "Check each acceptance criterion against the files. Reject anything outside the task, and list every problem you find with the file it is in.";

/// Every preset the Missions window offers.
pub const MISSION_WORKERS: [WorkerPreset; 6] = [
    WorkerPreset {
        id: "claude-implementer",
        name: "Claude implementer",
        role: Role::Implement,
        provider: "claude",
        model: "sonnet",
        instructions: IMPLEMENT,
    },
    WorkerPreset {
        id: "claude-reviewer",
        name: "Claude reviewer",
        role: Role::Review,
        provider: "claude",
        model: "sonnet",
        instructions: REVIEW,
    },
    WorkerPreset {
        id: "codex-implementer",
        name: "Codex implementer",
        role: Role::Implement,
        provider: "codex",
        model: "",
        instructions: IMPLEMENT,
    },
    WorkerPreset {
        id: "codex-reviewer",
        name: "Codex reviewer",
        role: Role::Review,
        provider: "codex",
        model: "",
        instructions: REVIEW,
    },
    WorkerPreset {
        id: "agy-implementer",
        name: "Antigravity implementer",
        role: Role::Implement,
        provider: "agy",
        model: "",
        instructions: IMPLEMENT,
    },
    WorkerPreset {
        id: "agy-reviewer",
        name: "Antigravity reviewer",
        role: Role::Review,
        provider: "agy",
        model: "",
        instructions: REVIEW,
    },
];

/// Claude model aliases a mission may name.
pub const CLAUDE_MODELS: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];

/// Finds a preset by id, and by provider when one is given.
pub fn worker_preset(id: &str, provider: Option<&str>) -> Option<&'static WorkerPreset> {
    MISSION_WORKERS
        .iter()
        .find(|p| p.id == id && provider.is_none_or(|v| p.provider == v))
}

fn model_name_ok(model: &str) -> bool {
    let mut chars = model.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    first_ok && model.len() <= 60 && chars.all(|c| c.is_ascii_alphanumeric() || "_.:-".contains(c))
}

fn claude_model_ok(model: &str) -> bool {
    CLAUDE_MODELS.contains(&model)
        || model.strip_prefix("claude-").is_some_and(|rest| {
            (1..=60).contains(&rest.len())
                && rest
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
        })
}

/// True when a model name is acceptable for the provider; the empty name means the provider's default and is fine for every provider except Claude.
pub fn model_fits(provider: &str, model: &str) -> bool {
    if model.is_empty() {
        return provider != "claude";
    }
    if !model_name_ok(model) {
        return false;
    }
    if provider == "claude" {
        return claude_model_ok(model);
    }
    true
}

/// The plan's workers as the presets define them. Errors are the sentences the person sees when the choice cannot run.
pub fn resolve_workers(workers: &[Worker], allow_switch: bool) -> Result<Vec<Worker>, String> {
    let chosen = workers
        .iter()
        .map(|w| {
            worker_preset(&w.id, Some(&w.provider))
                .ok_or_else(|| "Choose workers from the list.".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let Some(first) = chosen.first() else {
        return Err("Choose a worker who can make the changes on the primary provider.".into());
    };
    let can_implement = chosen
        .iter()
        .any(|p| p.role == Role::Implement && (allow_switch || p.provider == first.provider));
    if !can_implement {
        return Err("Choose a worker who can make the changes on the primary provider.".into());
    }
    Ok(chosen
        .iter()
        .map(|p| Worker {
            id: p.id.into(),
            provider: p.provider.into(),
            model: Some(p.model.into()),
        })
        .collect())
}
