//! Checks a transcript handoff request, and names and prunes the saved handoff files.

use crate::handoff::{agent_key, HANDOFF_KEEP_FILES};
use dawsha_agents::scan::Agent;
use std::fs;
use std::io;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

const SESSION_ID_MAX: usize = 128;
const PROJECT_ID_MAX: usize = 128;
const CUT_TEXT_MAX: usize = 100_000;
const CUT_LATER_SAME_MAX: u64 = 10_000;
const SLUG_MAX: usize = 40;

/// The parts of a local date and time that a saved handoff file is named from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StampParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// A transcript handoff request as the window sends it, already checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffRequest {
    pub project_id: String,
    pub agent: Agent,
    pub session_id: String,
    /// Keep only what was said before this user message; `later_same` is how many identical ones follow it.
    pub cut: Option<HandoffCut>,
}

/// Where a handoff transcript is cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffCut {
    pub text: String,
    pub later_same: u64,
}

fn agent_from_key(key: &str) -> Option<Agent> {
    match key {
        "claude" => Some(Agent::Claude),
        "codex" => Some(Agent::Codex),
        "agy" => Some(Agent::Agy),
        _ => None,
    }
}

fn session_id_ok(text: &str) -> bool {
    (1..=SESSION_ID_MAX).contains(&text.len())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Checks a transcript request; the window never names a folder or a file, only a project, an agent and a session.
pub fn parse_handoff_request(value: &serde_json::Value) -> Option<HandoffRequest> {
    let object = value.as_object()?;
    let project_id = object.get("projectId")?.as_str()?;
    if project_id.is_empty() || project_id.chars().count() > PROJECT_ID_MAX {
        return None;
    }
    let agent = agent_from_key(object.get("agent")?.as_str()?)?;
    let session_id = object.get("sessionId")?.as_str()?;
    if !session_id_ok(session_id) {
        return None;
    }
    let cut = match object.get("cut") {
        None => None,
        Some(raw) => Some(parse_cut(raw)?),
    };
    Some(HandoffRequest {
        project_id: project_id.to_string(),
        agent,
        session_id: session_id.to_string(),
        cut,
    })
}

fn parse_cut(raw: &serde_json::Value) -> Option<HandoffCut> {
    let object = raw.as_object()?;
    let text = object.get("text")?.as_str()?;
    if text.is_empty() || text.chars().count() > CUT_TEXT_MAX {
        return None;
    }
    let later_same = object
        .get("laterSame")?
        .as_u64()
        .filter(|count| *count <= CUT_LATER_SAME_MAX)?;
    Some(HandoffCut {
        text: text.to_string(),
        later_same,
    })
}

fn two(value: u32) -> String {
    format!("{value:02}")
}

/// `<project>-<agent>-<yyyymmdd>-<hhmmss>.md`, with the project reduced to safe ASCII letters, digits and dashes.
pub fn handoff_file_name(project: &str, agent: Agent, when: StampParts) -> String {
    let folded: String = project
        .nfkd()
        .map(|c| {
            if c.is_ascii() {
                c.to_string()
            } else {
                "-".to_string()
            }
        })
        .collect();
    let dashed = folded
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug: String = dashed.chars().take(SLUG_MAX).collect();
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { "project" } else { slug };
    let day = format!("{:04}{}{}", when.year, two(when.month), two(when.day));
    let time = format!("{}{}{}", two(when.hour), two(when.minute), two(when.second));
    format!("{slug}-{}-{day}-{time}.md", agent_key(agent))
}

/// Names to delete so that only the newest `keep` handoff files remain. Only `.md` names are ever listed.
pub fn stale_handoffs(files: &[(String, f64)], keep: usize) -> Vec<String> {
    let mut markdown: Vec<&(String, f64)> = files
        .iter()
        .filter(|(name, _)| name.ends_with(".md"))
        .collect();
    markdown.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    markdown
        .into_iter()
        .skip(keep)
        .map(|(name, _)| name.clone())
        .collect()
}

/// Deletes the oldest handoff files in `dir` beyond the newest `HANDOFF_KEEP_FILES`.
pub fn prune_handoffs(dir: &Path) -> io::Result<()> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let modified = entry.metadata().and_then(|info| info.modified()).ok();
        if let Some(time) =
            modified.and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        {
            files.push((name, time.as_secs_f64() * 1000.0));
        }
    }
    for name in stale_handoffs(&files, HANDOFF_KEEP_FILES) {
        fs::remove_file(dir.join(name))?;
    }
    Ok(())
}
