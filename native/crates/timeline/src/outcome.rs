//! The result of a tool call as the agent logs record it: its output, whether it failed, and its exit code.

use crate::transcript::{first_string, parse_json};
use regex::Regex;
use serde_json::Value;

/// What a tool call printed and how it ended.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub output: String,
    pub failed: bool,
    pub exit_code: Option<i64>,
    /// The structured patch Claude Code attaches to an edit result.
    pub patch: Option<Vec<Value>>,
}

fn failure_text(output: &str) -> bool {
    Regex::new(r"(?im)^(?:error:|apply_patch verification failed:|failed to (?:apply|write|edit)|permission denied)")
        .is_ok_and(|re| re.is_match(output.trim()))
}

fn exit_code_text(output: &str) -> Option<i64> {
    let re = Regex::new(r"Exit code:\s*(-?\d+)").ok()?;
    re.captures(output)?.get(1)?.as_str().parse().ok()
}

fn is_true(value: Option<&Value>) -> bool {
    value.and_then(Value::as_bool) == Some(true)
}

/// Reads a Codex function output, which is either a JSON object or plain text.
pub fn codex_output(raw: &Value) -> Outcome {
    let value = parse_json(raw);
    if value.is_object() {
        let exit_code = value
            .get("metadata")
            .and_then(|metadata| metadata.get("exit_code"))
            .and_then(Value::as_i64);
        let output = match first_string(&value, &["output"]) {
            "" => first_string(&value, &["error"]).to_string(),
            text => text.to_string(),
        };
        let failed = is_true(value.get("isError"))
            || is_true(value.get("is_error"))
            || value.get("error").is_some()
            || exit_code.is_some_and(|code| code != 0)
            || failure_text(&output);
        return Outcome {
            output,
            failed,
            exit_code,
            patch: None,
        };
    }
    let output = value.as_str().unwrap_or("").to_string();
    let exit_code = exit_code_text(&output);
    let failed = exit_code.is_some_and(|code| code != 0) || failure_text(&output);
    Outcome {
        output,
        failed,
        exit_code,
        patch: None,
    }
}
