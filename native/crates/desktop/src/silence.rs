//! When a working session has gone silent: no output and nothing new in its log for ten minutes.

use crate::frame::model::State;
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

pub const SILENT_AFTER: Duration = Duration::from_secs(10 * 60);

/// The whole minutes a session has been silent, when that is long enough to say. A session that is not working
/// (waiting for a permission included) or that runs a command it reported is never silent.
pub fn silent_minutes(
    state: State,
    since_output: Duration,
    since_log: Option<Duration>,
    command_running: bool,
) -> Option<u64> {
    if state != State::Working || command_running {
        return None;
    }
    let quiet = since_log.map_or(since_output, |log| log.min(since_output));
    (quiet >= SILENT_AFTER).then_some(quiet.as_secs() / 60)
}

pub fn words(minutes: u64) -> String {
    format!("Silent for {minutes} min")
}

const COMMAND_TOOLS: [&str; 8] = [
    "Bash",
    "PowerShell",
    "Task",
    "Agent",
    "exec_command",
    "shell",
    "shell_command",
    "local_shell",
];

/// Whether the end of a log shows a command or helper that has started and not answered.
pub fn command_running(log: &str) -> bool {
    let mut open: HashSet<String> = HashSet::new();
    for line in log.lines() {
        if !line.contains("tool_use") && !line.contains("call_id") {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(parts) = record.pointer("/message/content").and_then(Value::as_array) {
            for part in parts {
                match part["type"].as_str() {
                    Some("tool_use") => started(&mut open, &part["name"], &part["id"]),
                    Some("tool_result") => ended(&mut open, &part["tool_use_id"]),
                    _ => {}
                }
            }
        }
        let payload = &record["payload"];
        match payload["type"].as_str() {
            Some("function_call" | "custom_tool_call" | "local_shell_call") => {
                let name = match payload["type"].as_str() {
                    Some("local_shell_call") => Value::from("local_shell"),
                    _ => payload["name"].clone(),
                };
                started(&mut open, &name, &payload["call_id"]);
            }
            Some("function_call_output" | "custom_tool_call_output") => {
                ended(&mut open, &payload["call_id"]);
            }
            _ => {}
        }
    }
    !open.is_empty()
        || crate::chat_compose::background_work(log)
            .iter()
            .any(|work| work.status == crate::chat_compose::WorkStatus::Running)
}

fn started(open: &mut HashSet<String>, name: &Value, id: &Value) {
    let command = name
        .as_str()
        .is_some_and(|name| COMMAND_TOOLS.contains(&name));
    if let Some(id) = id.as_str().filter(|_| command) {
        open.insert(id.to_string());
    }
}

fn ended(open: &mut HashSet<String>, id: &Value) {
    if let Some(id) = id.as_str() {
        open.remove(id);
    }
}
