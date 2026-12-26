//! The MCP tools of `dawsha-notes`: the person's notes and tasks, as far as the calling session may see them. There is no
//! way to delete one.

use std::io::{self, BufRead, Write};

use crate::missions_mcp::{serve, Server};
use serde_json::{json, Map, Value};

/// The tools in the order the MCP page lists them.
pub const TOOLS: [&str; 5] = [
    "notes_list",
    "notes_add",
    "notes_edit",
    "notes_check",
    "notes_link",
];
/// The most characters of a title.
pub const TITLE_MAX: usize = 300;
/// The most characters of a note's text.
pub const BODY_MAX: usize = 20_000;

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

fn tools() -> Value {
    let id = json!({ "type": "string", "minLength": 1, "maxLength": 64 });
    let title = json!({ "type": "string", "minLength": 1, "maxLength": TITLE_MAX });
    let body = json!({ "type": "string", "maxLength": BODY_MAX });
    let flag = json!({ "type": "boolean" });
    let word = json!({ "type": "string", "maxLength": 200 });
    json!([
        tool(
            "notes_list",
            "Read the notes and tasks of this session's project and the general ones. Long note texts are cut; give an id to read one whole.",
            json!({ "id": id }),
            &[],
        ),
        tool(
            "notes_add",
            "Add a task or a note, marked with your name, under this session's project. Set general for one without a project, and link to tie it to this session. A mermaid code block in a note's text is drawn as a diagram.",
            json!({ "title": title, "body": body, "kind": { "type": "string", "enum": ["task", "note"] }, "general": flag, "link": flag }),
            &["title"],
        ),
        tool(
            "notes_edit",
            "Change the title or text of a note or task you added. A mermaid code block in a note's text is drawn as a diagram.",
            json!({ "id": id, "title": title, "body": body }),
            &["id"],
        ),
        tool(
            "notes_check",
            "Check a task off, or back.",
            json!({ "id": id, "done": flag }),
            &["id", "done"],
        ),
        tool(
            "notes_link",
            "Link a note or task to a session (\"this\" or an id from notes_list) or to an orchestrator task (run and task).",
            json!({ "id": id, "session": word, "run": word, "task": word }),
            &["id"],
        ),
    ])
}

fn id_of(input: &Map<String, Value>) -> Result<String, String> {
    input
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty() && id.len() <= 64 && !id.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| "Give an id from notes_list.".into())
}

/// The named text fields of `input`, checked, as the object the window reads.
fn texts(input: &Map<String, Value>, keys: &[&str]) -> Result<Map<String, Value>, String> {
    let mut found = Map::new();
    for key in keys {
        let Some(value) = input.get(*key) else {
            continue;
        };
        let text = value.as_str().ok_or(WRONG)?;
        let count = text.chars().count();
        let fits = match *key {
            "title" => {
                count <= TITLE_MAX && !text.trim().is_empty() && !text.chars().any(char::is_control)
            }
            "body" => {
                count <= BODY_MAX
                    && !text
                        .chars()
                        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            }
            _ => count <= 200 && !text.chars().any(char::is_control),
        };
        if !fits {
            return Err(match *key {
                "title" => format!("Give a title of 1 to {TITLE_MAX} characters on one line."),
                "body" => format!("Give a text of at most {BODY_MAX} characters."),
                _ => WRONG.into(),
            });
        }
        found.insert((*key).to_owned(), value.clone());
    }
    Ok(found)
}

fn flag(input: &Map<String, Value>, key: &str) -> Result<Option<bool>, String> {
    input
        .get(key)
        .map(|value| value.as_bool().ok_or_else(|| WRONG.to_owned()))
        .transpose()
}

/// Maps a validated tool call to the words sent to the window.
pub fn request_args(name: &str, input: &Value) -> Result<Vec<String>, String> {
    let allowed: &[&str] = match name {
        "notes_list" => &["id"],
        "notes_add" => &["title", "body", "kind", "general", "link"],
        "notes_edit" => &["id", "title", "body"],
        "notes_check" => &["id", "done"],
        "notes_link" => &["id", "session", "run", "task"],
        _ => return Err("Unknown tool.".into()),
    };
    let input = input
        .as_object()
        .filter(|input| input.keys().all(|key| allowed.contains(&key.as_str())))
        .ok_or(WRONG)?;
    let mut words = vec!["notes".to_owned()];
    match name {
        "notes_list" => {
            words.push("list".into());
            if input.contains_key("id") {
                words.push(id_of(input)?);
            }
        }
        "notes_add" => {
            let mut item = texts(input, &["title", "body", "kind"])?;
            if !item.contains_key("title")
                || item
                    .get("kind")
                    .is_some_and(|kind| kind != "task" && kind != "note")
            {
                return Err(WRONG.into());
            }
            for key in ["general", "link"] {
                if let Some(on) = flag(input, key)? {
                    item.insert(key.to_owned(), on.into());
                }
            }
            words.extend(["add".into(), Value::Object(item).to_string()]);
        }
        "notes_edit" => {
            let change = texts(input, &["title", "body"])?;
            if change.is_empty() {
                return Err("Give a new title or text.".into());
            }
            words.extend([
                "edit".into(),
                id_of(input)?,
                Value::Object(change).to_string(),
            ]);
        }
        "notes_check" => {
            let done = flag(input, "done")?.ok_or(WRONG)?;
            words.extend(["check".into(), id_of(input)?, done.to_string()]);
        }
        _ => {
            let to = texts(input, &["session", "run", "task"])?;
            let session = to.contains_key("session");
            let task = to.contains_key("run") && to.contains_key("task");
            if session == task || (session && to.len() > 1) {
                return Err("Give a session, or a run and a task.".into());
            }
            words.extend(["link".into(), id_of(input)?, Value::Object(to).to_string()]);
        }
    }
    Ok(words)
}

/// Serves the notes tools over stdio.
pub fn serve_notes<R, W, F>(input: R, output: W, send: F) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    let server = Server {
        name: "dawsha-notes",
        tools,
        request_args,
    };
    serve(input, output, send, &server)
}
