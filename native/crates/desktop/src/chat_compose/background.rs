//! The background work a Claude session started: agents and commands that run while the conversation goes on.
//! A launch with no notification yet is running.

use serde_json::Value;
use std::collections::HashMap;

const TASKS_MAX: usize = 50;
const TITLE_MAX: usize = 160;
const REPORT_MAX: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkStatus {
    Running,
    Done,
    Failed,
    Stopped,
}

impl WorkStatus {
    pub fn words(self) -> &'static str {
        match self {
            WorkStatus::Running => "Running…",
            WorkStatus::Done => "Done",
            WorkStatus::Failed => "Failed",
            WorkStatus::Stopped => "Stopped",
        }
    }

    fn of(word: &str) -> Self {
        match word.trim().to_lowercase().as_str() {
            "completed" | "complete" | "done" => WorkStatus::Done,
            "failed" | "error" => WorkStatus::Failed,
            _ => WorkStatus::Stopped,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    /// The task id the log gives it.
    pub id: String,
    /// The id of the call that started it, which is also the id of its row in the thread.
    pub launch: String,
    pub title: String,
    /// The agent's type, or "Command".
    pub kind: String,
    /// In milliseconds since 1970; 0 when the log has no time.
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub status: WorkStatus,
    pub report: String,
}

/// "2 running · 3 done", leaving out what is zero.
pub fn summary(work: &[Work]) -> String {
    [
        (WorkStatus::Running, "running"),
        (WorkStatus::Done, "done"),
        (WorkStatus::Failed, "failed"),
        (WorkStatus::Stopped, "stopped"),
    ]
    .iter()
    .filter_map(|(status, word)| {
        let count = work.iter().filter(|w| w.status == *status).count();
        (count > 0).then(|| format!("{count} {word}"))
    })
    .collect::<Vec<_>>()
    .join(" · ")
}

pub fn elapsed(ms: i64) -> String {
    let total = (ms / 1000).max(0);
    let (hours, minutes, seconds) = (total / 3600, total % 3600 / 60, total % 60);
    if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

fn text_of(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn clip(text: &str, max: usize) -> String {
    text.trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(max)
        .collect()
}

fn tagged<'t>(body: &'t str, name: &str) -> Option<&'t str> {
    let (_, rest) = body.split_once(&format!("<{name}>"))?;
    let (inside, _) = rest.split_once(&format!("</{name}>"))?;
    Some(inside.trim())
}

fn texts(record: &Value) -> Vec<&str> {
    let content = record
        .pointer("/message/content")
        .or_else(|| record.get("content"));
    match content {
        Some(Value::String(text)) => vec![text],
        Some(Value::Array(parts)) => parts.iter().map(|part| text_of(&part["text"])).collect(),
        _ => Vec::new(),
    }
}

#[derive(Default)]
struct Tracker {
    uses: HashMap<String, Value>,
    work: Vec<(String, Work)>,
}

impl Tracker {
    fn used(&mut self, part: &Value) {
        let name = text_of(&part["name"]);
        let input = &part["input"];
        if name == "Agent" || name == "Task" || input["run_in_background"] == true {
            self.uses
                .insert(text_of(&part["id"]).to_string(), input.clone());
        }
    }

    fn launched(&mut self, tool_use: &str, result: &Value, at: i64) {
        let input = self.uses.remove(tool_use).unwrap_or_default();
        let agent = result["isAsync"] == true && result["status"] == "async_launched";
        let id = if agent {
            text_of(&result["agentId"])
        } else {
            text_of(&result["backgroundTaskId"])
        };
        if id.is_empty() {
            return;
        }
        let command = text_of(&input["command"])
            .lines()
            .next()
            .unwrap_or_default();
        let title = [
            text_of(&input["description"]),
            text_of(&result["description"]),
            command,
            if agent {
                "Background agent"
            } else {
                "Background command"
            },
        ]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or_default();
        let kind = match (agent, text_of(&input["subagent_type"])) {
            (true, "") => "Agent",
            (true, kind) => kind,
            _ => "Command",
        };
        self.work.push((
            tool_use.to_string(),
            Work {
                id: id.to_string(),
                launch: tool_use.to_string(),
                title: clip(title, TITLE_MAX),
                kind: kind.to_string(),
                started_at: at,
                finished_at: None,
                status: WorkStatus::Running,
                report: String::new(),
            },
        ));
    }

    fn notified(&mut self, text: &str, at: Option<i64>) {
        for block in text.split("<task-notification>").skip(1) {
            let body = block.split("</task-notification>").next().unwrap_or(block);
            let (Some(task), Some(status)) = (tagged(body, "task-id"), tagged(body, "status"))
            else {
                continue;
            };
            let tool_use = tagged(body, "tool-use-id");
            let found = self
                .work
                .iter_mut()
                .find(|(used, work)| Some(used.as_str()) == tool_use || work.id == task);
            if let Some((_, work)) = found {
                let report = tagged(body, "result")
                    .or_else(|| tagged(body, "summary"))
                    .unwrap_or_default();
                work.status = WorkStatus::of(status);
                work.finished_at = at;
                work.report = clip(report, REPORT_MAX);
            }
        }
    }
}

fn millis(record: &Value) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text_of(&record["timestamp"]))
        .ok()
        .map(|at| at.timestamp_millis())
}

/// The session's background work, oldest first.
pub fn background_work(log: &str) -> Vec<Work> {
    let mut tracker = Tracker::default();
    for line in log.lines() {
        if !["tool_use", "tool_result", "task-notification"]
            .iter()
            .any(|word| line.contains(word))
        {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if record["isSidechain"] == true {
            continue;
        }
        let at = millis(&record);
        if let Some(Value::Array(parts)) = record.pointer("/message/content") {
            for part in parts {
                match text_of(&part["type"]) {
                    "tool_use" => tracker.used(part),
                    "tool_result" => tracker.launched(
                        text_of(&part["tool_use_id"]),
                        &record["toolUseResult"],
                        at.unwrap_or_default(),
                    ),
                    _ => {}
                }
            }
        }
        if record["type"] != "assistant" {
            for text in texts(&record) {
                tracker.notified(text, at);
            }
        }
    }
    let extra = tracker.work.len().saturating_sub(TASKS_MAX);
    tracker
        .work
        .into_iter()
        .skip(extra)
        .map(|(_, work)| work)
        .collect()
}
