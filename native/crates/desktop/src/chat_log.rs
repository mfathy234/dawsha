//! Reads an agent's session log for the Chat view: its turns (the part the chat shows), how many handover texts it holds, and
//! the to-do list the agent last wrote. It runs on a background task, so the window never waits for the log.

use crate::chat::{handovers_in, part_of, TRANSCRIPT_MAX_BYTES};
use dawsha_chat::todo::Progress;
use dawsha_chat::transcript::read_file;
use dawsha_chat::Turn;
use dawsha_sessions::timeline::log_locator;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use serde_json::Value;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// The sentence shown when the agents' folders cannot be found.
const NO_HOME: &str = "Could not find your home folder.";
/// How much of the end of a log is searched for the latest to-do list.
const TODO_TAIL_BYTES: u64 = 2 * 1024 * 1024;

/// What one read of a log gives the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRead {
    /// The turns of the requested part of the log.
    pub turns: Vec<Turn>,
    /// How many handover texts the whole log holds.
    pub handovers: usize,
    /// The to-do list the agent last wrote, if any.
    pub todo: Option<Progress>,
}

/// Reads the part of the log `part` names (see [`part_of`]). Without a request, or when the log is not there yet, the chat is empty.
pub fn read_log(
    homes: Option<&SessionHomes>,
    request: Option<LogRequest>,
    part: Option<usize>,
) -> Result<LogRead, String> {
    let empty = LogRead {
        turns: Vec::new(),
        handovers: 0,
        todo: None,
    };
    let Some(request) = request else {
        return Ok(empty);
    };
    let homes = homes.ok_or_else(|| NO_HOME.to_string())?;
    let mut locate = log_locator(homes.clone());
    let Some(path) = locate(&request) else {
        return Ok(empty);
    };
    let whole = read_file(agent_name(request.agent), &path, TRANSCRIPT_MAX_BYTES)
        .map_err(|error| format!("The chat log could not be read: {error}"))?;
    let todo = read_tail(&path).ok().and_then(|text| latest_todo(&text));
    Ok(LogRead {
        turns: part_of(&whole, part),
        handovers: handovers_in(&whole),
        todo,
    })
}

/// The name the transcript reader uses for an agent.
pub fn agent_name(agent: LogAgent) -> &'static str {
    match agent {
        LogAgent::Claude => "claude",
        LogAgent::Codex => "codex",
        LogAgent::Agy => "agy",
    }
}

fn read_tail(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TODO_TAIL_BYTES)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The newest TodoWrite call in a Claude log: how many steps are done, and the step under way (or the next one).
pub fn latest_todo(text: &str) -> Option<Progress> {
    let steps = text
        .lines()
        .rev()
        .filter(|line| line.contains("TodoWrite"))
        .find_map(todos_of_line)?;
    if steps.is_empty() {
        return None;
    }
    let done = steps
        .iter()
        .filter(|step| step.status == "completed")
        .count();
    let current = steps
        .iter()
        .find(|step| step.status == "in_progress")
        .or_else(|| steps.iter().find(|step| step.status != "completed"))
        .map(|step| step.label.clone())
        .unwrap_or_default();
    Some(Progress {
        done,
        total: steps.len(),
        current,
    })
}

struct Step {
    status: String,
    label: String,
}

fn todos_of_line(line: &str) -> Option<Vec<Step>> {
    let record: Value = serde_json::from_str(line).ok()?;
    let content = record.pointer("/message/content")?.as_array()?;
    let todos = content
        .iter()
        .filter(|part| {
            part.get("type").and_then(Value::as_str) == Some("tool_use")
                && part.get("name").and_then(Value::as_str) == Some("TodoWrite")
        })
        .find_map(|part| part.pointer("/input/todos")?.as_array())?;
    Some(
        todos
            .iter()
            .map(|todo| {
                let status = todo
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("pending");
                let label = if status == "in_progress" {
                    todo.get("activeForm").and_then(Value::as_str)
                } else {
                    None
                }
                .or_else(|| todo.get("content").and_then(Value::as_str))
                .unwrap_or("")
                .to_string();
                Step {
                    status: status.to_string(),
                    label,
                }
            })
            .collect(),
    )
}
