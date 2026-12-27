//! The MCP server `dawsha-orchestrator`. A task's session gets the worker tools, the Orchestrator's own session the others.
//! The window decides who is calling from the pane, so the list a session was given grants nothing by itself.

use std::io::{self, BufRead, Write};

use crate::missions_mcp::{serve, Server};
use serde_json::{json, Value};

/// The most bytes of one call's arguments.
pub const ARGUMENTS_MAX: usize = 100_000;
/// The tools of a task's session. Which of them one session may use depends on what it is there for; the window says
/// so plainly when a session calls one that is not its own.
pub const WORKER_TOOLS: [&str; 7] = [
    "ask",
    "report",
    "work_get",
    "rules_get",
    "tried",
    "found",
    "weed",
];
/// The tools of the Orchestrator's own session.
pub const PLANNER_TOOLS: [&str; 7] = [
    "plan_set",
    "task_start",
    "task_accept",
    "rule_add",
    "answer",
    "work_get",
    "rules_get",
];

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

fn text() -> Value {
    json!({ "type": "string" })
}

fn list() -> Value {
    json!({ "type": "array", "items": { "type": "string" } })
}

fn options() -> Value {
    json!({ "type": "array", "maxItems": 3, "items": { "type": "string" } })
}

fn definition(name: &str) -> Value {
    match name {
        "ask" => tool(
            name,
            "Ask the Orchestrator before you change something shared, or when no rule covers a choice. It waits for the answer. When it says the answer is not there yet, call ask again with only the question_id. To change a file outside your list, give it in files: only the person can agree.",
            json!({
                "question": text(), "why": text(), "options": options(), "question_id": text(),
                "files": { "type": "array", "maxItems": 20, "items": text() }
            }),
            &[],
        ),
        "report" => tool(
            name,
            "Say where your task stands: every step with its done flag and one line of summary. Set finished to true when the work is complete. When you fixed a finding, say in check, in one line, what the test you added guards.",
            json!({
                "steps": { "type": "array", "maxItems": 30, "items": {
                    "type": "object",
                    "properties": { "text": text(), "done": { "type": "boolean" } },
                    "required": ["text"],
                    "additionalProperties": false
                } },
                "summary": text(),
                "finished": { "type": "boolean" },
                "check": text()
            }),
            &[],
        ),
        "tried" => tool(
            name,
            "Show what you tried in the app once Dawsha asks for it: a title, whether it worked, and the path of a picture saved in your worktree or the temp folder. With worked false, say what went wrong in note. When there is nothing to see or the app cannot be opened, set nothing_to_see and give the reason in note.",
            json!({
                "title": text(), "worked": { "type": "boolean" }, "picture": text(), "note": text(),
                "nothing_to_see": { "type": "boolean" }
            }),
            &[],
        ),
        "found" => tool(
            name,
            "Only for a session that tries to break the finished work: report one problem. Give a title, what goes wrong, the steps with what you expected and what came, shown true only when you saw it happen, the path of a picture when there is something to see, and in about the id of the task it belongs to.",
            json!({
                "title": text(), "what": text(), "steps": text(), "shown": { "type": "boolean" },
                "picture": text(), "about": text()
            }),
            &["title", "what", "shown"],
        ),
        "weed" => tool(
            name,
            "Only for the night's clean-up session: hand in the one small clean-up you just made, with a short title. Dawsha runs the checks and commits it, or puts it back and says why. The person keeps it or drops it.",
            json!({ "title": text() }),
            &["title"],
        ),
        "work_get" => tool(name, "Read the goal, the tasks of the plan, who does what and the open questions.", json!({}), &[]),
        "rules_get" => tool(name, "Read the project rules.", json!({}), &[]),
        "plan_set" => tool(
            name,
            "Write the whole plan. Nothing starts until the person agrees to it; new or widened tasks need that again.",
            json!({ "tasks": { "type": "array", "minItems": 1, "maxItems": 40, "items": {
                "type": "object",
                "properties": {
                    "id": text(), "title": text(), "goal": text(),
                    "may_change": list(), "reads": list(), "needs": list(),
                    "size": { "type": "string", "enum": ["small", "normal", "hard"] }
                },
                "required": ["id", "title", "goal", "may_change"],
                "additionalProperties": false
            } } }),
            &["tasks"],
        ),
        "task_start" => tool(
            name,
            "Start a waiting task of the agreed plan now, in its own worktree. Dawsha also starts tasks by itself.",
            json!({ "task": text() }),
            &["task"],
        ),
        "task_accept" => tool(
            name,
            "Accept a task whose checks passed, or send it back with what is missing.",
            json!({ "task": text(), "accept": { "type": "boolean" }, "feedback": text() }),
            &["task", "accept"],
        ),
        "rule_add" => tool(name, "Save a lasting decision as a project rule.", json!({ "text": text() }), &["text"]),
        _ => tool(
            "answer",
            "Answer a worker's question (question_id, answer, and allowed for a yes or no). Set no_rule when no project rule covered it. Set to_person to leave it to the person. To ask the person something yourself, give question, why, options and the task it holds up.",
            json!({
                "question_id": text(), "answer": text(), "allowed": { "type": "boolean" },
                "no_rule": { "type": "boolean" }, "to_person": { "type": "boolean" },
                "question": text(), "why": text(), "options": options(), "task": text()
            }),
            &[],
        ),
    }
}

fn listed(names: &[&str]) -> Value {
    Value::Array(names.iter().map(|name| definition(name)).collect())
}

fn worker_tools() -> Value {
    listed(&WORKER_TOOLS)
}

fn planner_tools() -> Value {
    listed(&PLANNER_TOOLS)
}

/// Maps a tool call to the words sent to the window, which reads and checks the arguments.
pub fn request_args(name: &str, input: &Value) -> Result<Vec<String>, String> {
    if !WORKER_TOOLS.contains(&name) && !PLANNER_TOOLS.contains(&name) {
        return Err("Unknown tool.".into());
    }
    let properties = &definition(name)["inputSchema"]["properties"];
    let known = input
        .as_object()
        .is_some_and(|given| given.keys().all(|key| properties.get(key).is_some()));
    let text = input.to_string();
    if !known || text.len() > ARGUMENTS_MAX {
        return Err("Invalid tool arguments.".into());
    }
    Ok(vec!["orch".into(), name.into(), text])
}

/// Serves the tools over stdio; `planner` picks the Orchestrator's list.
pub fn serve_stdio<R, W, F>(input: R, output: W, send: F, planner: bool) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    let server = Server {
        name: "dawsha-orchestrator",
        tools: if planner { planner_tools } else { worker_tools },
        request_args,
    };
    serve(input, output, send, &server)
}
