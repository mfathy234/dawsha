//! Mission plan types and the pure rules every plan must pass: validation, path safety, overlap and impact.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::limits::{js_len, LABEL_CHARS, PLAN_CHARS, TEXT_CHARS, VERIFY_COMMAND_CHARS};

/// The agent providers a mission worker may use.
pub const AGENTS: [&str; 3] = ["claude", "codex", "agy"];

/// One unit of work in a plan: the files it owns, the criteria a reviewer checks and what it waits for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionTask {
    pub id: String,
    pub title: String,
    pub milestone: String,
    pub repo: String,
    pub paths: Vec<String>,
    pub needs: Vec<String>,
    pub tests: Vec<String>,
    pub minutes: i64,
    pub quota: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_command: Option<String>,
}

/// A worker the plan may use, by provider and optional model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Worker {
    pub id: String,
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// Whether the engine runs every task on its own or stops after each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Autonomy {
    Continuous,
    Step,
}

/// A complete mission plan as the person approved it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bases: Option<BTreeMap<String, String>>,
    pub title: String,
    pub constraints: String,
    pub tasks: Vec<MissionTask>,
    pub workers: Vec<Worker>,
    pub reserve: i64,
    pub retries: i64,
    pub parallel: i64,
    pub autonomy: Autonomy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_switch: Option<bool>,
}

/// Where a task's verification gate stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerifyStatus {
    Pending,
    Passed,
    Failed,
    Error,
}

/// Whether a value is a plain single-line label of at most `max` characters.
fn label_ok(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && js_len(text) <= max && !text.contains('\0')
}

fn text_ok(text: &str) -> bool {
    label_ok(text, TEXT_CHARS)
}

/// Accepts a verification command: short, non-empty and a single line.
pub fn valid_verify_command(command: &str) -> bool {
    !command.trim().is_empty()
        && js_len(command) <= VERIFY_COMMAND_CHARS
        && !command.contains(['\0', '\r', '\n'])
}

fn reserved_name(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or("");
    let device = matches!(stem, "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.as_bytes()[3].is_ascii_digit());
    device && (stem.len() == lower.len() || lower.as_bytes()[stem.len()] == b'.')
}

fn secret_name(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    lower == ".git"
        || lower.starts_with(".env")
        || matches!(
            lower.as_str(),
            ".npmrc" | ".ssh" | ".aws" | ".netrc" | "id_rsa"
        )
        || lower.starts_with("credentials")
        || [".pem", ".pfx", ".key"]
            .iter()
            .any(|ext| lower.ends_with(ext))
        || reserved_name(part)
}

fn segment_ok(part: &str) -> bool {
    let mut chars = part.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || "_.@+-".contains(c));
    first_ok
        && chars.all(|c| c.is_ascii_alphanumeric() || "_.@+ -".contains(c))
        && !part.ends_with(['.', ' '])
        && !secret_name(part)
}

/// True when a repository-relative path is safe for a task to own.
pub fn allowed_path(path: &str) -> bool {
    label_ok(path, LABEL_CHARS) && path.split('/').all(segment_ok)
}

fn unique_ids<'a>(ids: impl Iterator<Item = &'a str>, count: usize) -> Result<Vec<String>, String> {
    let ids: Vec<String> = ids.map(str::to_string).collect();
    let unique: std::collections::BTreeSet<&String> = ids.iter().collect();
    let good = |id: &String| {
        label_ok(id, LABEL_CHARS)
            && (1..=64).contains(&id.len())
            && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    if unique.len() != count || ids.iter().any(|id| !good(id)) {
        return Err("Use unique alphanumeric identifiers.".into());
    }
    Ok(ids)
}

fn check_settings(plan: &Plan) -> Result<(), String> {
    let workers = i64::try_from(plan.workers.len()).unwrap_or(i64::MAX);
    let ok = label_ok(&plan.title, LABEL_CHARS)
        && text_ok(&plan.constraints)
        && (1..=250).contains(&plan.tasks.len())
        && (2..=16).contains(&workers)
        && (1..=workers).contains(&plan.parallel)
        && (0..=99).contains(&plan.reserve)
        && (0..=3).contains(&plan.retries);
    if ok {
        Ok(())
    } else {
        Err("Invalid mission settings.".into())
    }
}

fn check_task(task: &MissionTask, plan: &Plan, ids: &std::collections::BTreeSet<&str>) -> bool {
    let lower: std::collections::BTreeSet<String> =
        task.paths.iter().map(|p| p.to_lowercase()).collect();
    text_ok(&task.title)
        && label_ok(&task.repo, LABEL_CHARS)
        && label_ok(&task.milestone, LABEL_CHARS)
        && (1..=100).contains(&task.paths.len())
        && task.paths.iter().all(|p| allowed_path(p))
        && lower.len() == task.paths.len()
        && (1..=50).contains(&task.tests.len())
        && task.tests.iter().all(|t| text_ok(t))
        && (1..=10080).contains(&task.minutes)
        && (1..=100 - plan.reserve).contains(&task.quota)
        && task
            .verify_command
            .as_deref()
            .is_none_or(valid_verify_command)
        && task.needs.len() <= ids.len()
        && task.needs.iter().all(|id| ids.contains(id.as_str()))
}

/// Checks a plan before it is stored or approved; the error is the sentence to show the person.
pub fn validate_plan(plan: &Plan) -> Result<(), String> {
    check_settings(plan)?;
    if js_len(&serde_json::to_string(plan).unwrap_or_default()) > PLAN_CHARS {
        return Err("This plan is too large. Split it into smaller missions.".into());
    }
    unique_ids(
        plan.workers.iter().map(|w| w.id.as_str()),
        plan.workers.len(),
    )?;
    if plan
        .workers
        .iter()
        .any(|w| !AGENTS.contains(&w.provider.as_str()))
    {
        return Err("Unknown provider.".into());
    }
    let ids = unique_ids(plan.tasks.iter().map(|t| t.id.as_str()), plan.tasks.len())?;
    let id_set: std::collections::BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    if plan.tasks.iter().any(|t| !check_task(t, plan, &id_set)) {
        return Err("Check paths, tests, estimates and dependencies.".into());
    }
    check_acyclic(&plan.tasks)
}

fn check_acyclic(tasks: &[MissionTask]) -> Result<(), String> {
    let mut open: std::collections::BTreeSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    while !open.is_empty() {
        let ready = tasks.iter().find(|t| {
            open.contains(t.id.as_str()) && t.needs.iter().all(|id| !open.contains(id.as_str()))
        });
        let Some(ready) = ready else {
            return Err("Circular dependency.".into());
        };
        open.remove(ready.id.as_str());
    }
    Ok(())
}

/// Task ids whose work must be redone when `changed` tasks change: the changed tasks and everything downstream of them, in plan order.
pub fn impacted(tasks: &[MissionTask], changed: &[String]) -> Vec<String> {
    let mut affected: std::collections::BTreeSet<String> = changed.iter().cloned().collect();
    loop {
        let before = affected.len();
        for task in tasks {
            if task.needs.iter().any(|id| affected.contains(id)) {
                affected.insert(task.id.clone());
            }
        }
        if affected.len() == before {
            break;
        }
    }
    tasks
        .iter()
        .filter(|t| affected.contains(&t.id))
        .map(|t| t.id.clone())
        .collect()
}

fn scoped_paths(task: &MissionTask) -> Vec<String> {
    task.paths
        .iter()
        .map(|p| {
            format!("{}/{}/", task.repo, p)
                .replace('\\', "/")
                .to_lowercase()
        })
        .collect()
}

/// True when two tasks own a path that is the same as, or inside, a path the other owns.
pub fn overlaps(a: &MissionTask, b: &MissionTask) -> bool {
    let (left, right) = (scoped_paths(a), scoped_paths(b));
    left.iter().any(|x| {
        right
            .iter()
            .any(|y| x.starts_with(y.as_str()) || y.starts_with(x.as_str()))
    })
}
