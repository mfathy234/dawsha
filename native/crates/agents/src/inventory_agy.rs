//! Retells an Antigravity transcript step as the Claude record that says the same, for the inventory.

use dawsha_timeline::agy::{self, AgyCall};
use serde_json::{json, Value};
use std::collections::VecDeque;

const WAITING_MAX: usize = 200;

/// Calls whose output has not arrived, in the order the outputs come.
#[derive(Clone, Debug, Default)]
pub(crate) struct Waiting(VecDeque<String>);

impl Waiting {
    /// The record of one step, or `None` for a step the inventory has no use for.
    pub(crate) fn retell(&mut self, record: &Value) -> Option<Value> {
        let at = record["created_at"].clone();
        let text = record["content"].as_str().unwrap_or("");
        match record["type"].as_str()? {
            "USER_INPUT" => Some(json!({
                "type": "user",
                "timestamp": at,
                "message": { "content": agy::user_text(text) },
            })),
            "PLANNER_RESPONSE" => Some(self.planner(record, at)),
            "GENERIC" => {
                let id = self.0.pop_front()?;
                Some(json!({
                    "type": "user",
                    "timestamp": at,
                    "message": { "content": [{
                        "type": "tool_result",
                        "tool_use_id": id,
                        "content": agy::output(text),
                        "is_error": record["status"] == "ERROR",
                    }] },
                }))
            }
            _ => None,
        }
    }

    fn planner(&mut self, record: &Value, at: Value) -> Value {
        let step = record["step_index"].as_u64().unwrap_or(0);
        let mut content = vec![json!({ "type": "text", "text": record["content"] })];
        for (index, call) in agy::calls(record).iter().enumerate() {
            let id = format!("c{step}.{index}");
            let (name, input) = retold(call);
            content.push(json!({ "type": "tool_use", "id": id, "name": name, "input": input }));
            self.0.push_back(id);
            if self.0.len() > WAITING_MAX {
                self.0.pop_front();
            }
        }
        json!({ "type": "assistant", "timestamp": at, "message": { "content": content } })
    }
}

/// A call in the names the inventory already understands: a shell command, a file written or read, a plan.
fn retold(call: &AgyCall) -> (String, Value) {
    let name = call.name.as_str();
    let lower = name.to_ascii_lowercase();
    let path = call.path();
    let (name, input) = match name {
        "run_command" => (
            "Bash",
            json!({
                "command": call.text("CommandLine"),
                "description": call.text("toolSummary"),
            }),
        ),
        "update_steps" => ("TodoWrite", json!({ "todos": call.todos() })),
        "read_file" => ("Read", json!({ "file_path": path })),
        _ if !path.is_empty() && (lower.contains("write") || lower.contains("create")) => (
            "Write",
            json!({ "file_path": path, "content": call.text("Content") }),
        ),
        _ if !path.is_empty()
            && ["edit", "replace", "patch"]
                .iter()
                .any(|word| lower.contains(word)) =>
        {
            (
                "Edit",
                json!({
                    "file_path": path,
                    "old_string": "",
                    "new_string": call.text("ReplacementContent"),
                }),
            )
        }
        _ => (name, Value::Object(call.args.clone())),
    };
    (name.to_string(), input)
}
