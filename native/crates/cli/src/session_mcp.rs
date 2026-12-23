//! The MCP tools an agent uses on its own session: `dawsha-plan` for the plan and the person's to-dos, `dawsha-checks` for
//! the project's checks.

use std::io::{self, BufRead, Write};

use crate::missions_mcp::{serve, Server};
use serde_json::{json, Value};

/// The most steps a plan holds.
pub const STEPS_MAX: usize = 50;
/// The most characters in one step or to-do.
pub const TEXT_MAX: usize = 300;
/// How a step can stand.
pub const STATUSES: [&str; 3] = ["pending", "in_progress", "completed"];

const WRONG: &str = "Invalid tool arguments.";

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }
    })
}

fn plan_tools() -> Value {
    let status = json!({ "type": "string", "enum": STATUSES });
    let text = json!({ "type": "string", "minLength": 1, "maxLength": TEXT_MAX });
    json!([
        tool("plan_get", "Read the plan Dawsha shows for this session: its numbered steps and their status.", json!({}), &[]),
        tool(
            "plan_set",
            "Replace the plan Dawsha shows for this session in its Plan tab. Send every step in order.",
            json!({ "steps": {
                "type": "array", "minItems": 1, "maxItems": STEPS_MAX,
                "items": {
                    "type": "object",
                    "properties": { "text": text, "status": status },
                    "required": ["text"],
                    "additionalProperties": false
                }
            } }),
            &["steps"],
        ),
        tool(
            "plan_step",
            "Change the status of one step of this session's plan.",
            json!({ "step": { "type": "integer", "minimum": 1, "maximum": STEPS_MAX }, "status": status }),
            &["step", "status"],
        ),
        tool("todos_list", "List the person's own to-dos from Dawsha's Home.", json!({}), &[]),
        tool("todos_add", "Add a to-do to the person's list on Dawsha's Home, under this session's project.", json!({ "text": text }), &["text"]),
        tool(
            "todos_check",
            "Tick or untick one of the person's to-dos. Take the id from todos_list.",
            json!({ "id": { "type": "string", "minLength": 1, "maxLength": 64 }, "done": { "type": "boolean" } }),
            &["id", "done"],
        ),
    ])
}

fn checks_tools() -> Value {
    json!([
        tool(
            "checks_get",
            "Read how this session's latest checks went. Set output to true for the end of each failed check's output.",
            json!({ "output": { "type": "boolean" } }),
            &[],
        ),
        tool(
            "checks_run",
            "Run the checks the person picked for this project. It returns at once; read the results with checks_get.",
            json!({}),
            &[],
        ),
    ])
}

fn only(input: &Value, allowed: &[&str]) -> Result<(), String> {
    let object = input.as_object().ok_or(WRONG)?;
    if object.keys().all(|key| allowed.contains(&key.as_str())) {
        Ok(())
    } else {
        Err(WRONG.into())
    }
}

/// One line of at most [`TEXT_MAX`] characters.
fn line(value: Option<&Value>) -> Result<String, String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| {
            !text.is_empty()
                && text.chars().count() <= TEXT_MAX
                && !text.chars().any(char::is_control)
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("Give a text of 1 to {TEXT_MAX} characters on one line."))
}

fn status(value: Option<&Value>) -> Result<String, String> {
    value
        .and_then(Value::as_str)
        .filter(|status| STATUSES.contains(status))
        .map(str::to_owned)
        .ok_or_else(|| format!("Give a status: {}.", STATUSES.join(", ")))
}

fn steps(input: &Value) -> Result<Value, String> {
    let steps = input
        .get("steps")
        .and_then(Value::as_array)
        .filter(|steps| (1..=STEPS_MAX).contains(&steps.len()))
        .ok_or_else(|| format!("Give 1 to {STEPS_MAX} steps."))?;
    steps
        .iter()
        .map(|step| {
            only(step, &["text", "status"])?;
            let state = match step.get("status") {
                None => STATUSES[0].to_owned(),
                given => status(given)?,
            };
            Ok(json!({ "text": line(step.get("text"))?, "status": state }))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(Value::Array)
}

/// Maps a validated tool call to the words sent to the window.
pub fn request_args(name: &str, input: &Value) -> Result<Vec<String>, String> {
    let allowed: &[&str] = match name {
        "plan_get" | "todos_list" | "checks_run" => &[],
        "plan_set" => &["steps"],
        "plan_step" => &["step", "status"],
        "todos_add" => &["text"],
        "todos_check" => &["id", "done"],
        "checks_get" => &["output"],
        _ => return Err("Unknown tool.".into()),
    };
    only(input, allowed)?;
    let words = match name {
        "plan_get" => vec!["plan".into(), "get".into()],
        "plan_set" => vec!["plan".into(), "set".into(), steps(input)?.to_string()],
        "plan_step" => {
            let step = input
                .get("step")
                .and_then(Value::as_u64)
                .filter(|step| (1..=STEPS_MAX as u64).contains(step))
                .ok_or("Give the number of a step from plan_get.")?;
            vec![
                "plan".into(),
                "step".into(),
                step.to_string(),
                status(input.get("status"))?,
            ]
        }
        "todos_list" => vec!["plan".into(), "todos".into()],
        "todos_add" => vec!["plan".into(), "todo-add".into(), line(input.get("text"))?],
        "todos_check" => {
            let id = line(input.get("id"))?;
            let done = input.get("done").and_then(Value::as_bool).ok_or(WRONG)?;
            vec!["plan".into(), "todo-check".into(), id, done.to_string()]
        }
        "checks_get" => {
            let output = match input.get("output") {
                None => false,
                Some(value) => value.as_bool().ok_or(WRONG)?,
            };
            vec!["checks".into(), "get".into(), output.to_string()]
        }
        _ => vec!["checks".into(), "run".into()],
    };
    Ok(words)
}

/// Serves the plan tools over stdio.
pub fn serve_plan<R, W, F>(input: R, output: W, send: F) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    let server = Server {
        name: "dawsha-plan",
        tools: plan_tools,
        request_args,
    };
    serve(input, output, send, &server)
}

/// Serves the checks tools over stdio.
pub fn serve_checks<R, W, F>(input: R, output: W, send: F) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    let server = Server {
        name: "dawsha-checks",
        tools: checks_tools,
        request_args,
    };
    serve(input, output, send, &server)
}
