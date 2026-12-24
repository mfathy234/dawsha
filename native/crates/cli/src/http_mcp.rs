//! The `dawsha-http` MCP server: the HTTP workspace tools, their schemas, and the CLI words each call becomes.

use std::io::{self, BufRead, Write};

use serde_json::{json, Map, Value};

use crate::missions_mcp::{serve, Server};

const MAX_ITERATIONS: u64 = 10_000;

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required, "additionalProperties": false }
    })
}

fn tools() -> Value {
    let text = json!({ "type": "string" });
    let variables = json!({ "type": "object", "additionalProperties": { "type": "string" } });
    json!([
        tool(
            "http_list",
            "List saved HTTP request paths in this pane workspace.",
            json!({}),
            &[]
        ),
        tool(
            "http_envs",
            "List environments and variable names, without their values.",
            json!({}),
            &[]
        ),
        tool(
            "http_run_request",
            "Run a saved request; writes may wait for human approval.",
            json!({ "path": text, "env": text, "variables": variables }),
            &["path"]
        ),
        tool(
            "http_send",
            "Send a curl command or METHOD URL; writes may wait for human approval.",
            json!({ "request": text, "env": text, "headers": { "type": "array", "items": text }, "data": text, "variables": variables }),
            &["request"]
        ),
        tool(
            "http_last_response",
            "Read recent masked responses sent by this pane (bodies capped at 20 KB).",
            json!({ "count": { "type": "integer", "minimum": 1, "maximum": 100 } }),
            &[]
        ),
        tool(
            "http_run_collection",
            "Run a collection or folder through the HTTP runner.",
            json!({ "path": text, "env": text, "iterations": { "type": "integer", "minimum": 1, "maximum": MAX_ITERATIONS }, "dataFile": text }),
            &["path"]
        ),
        tool(
            "http_mock",
            "List, start or stop local mock servers; changes may need approval.",
            json!({ "action": { "type": "string", "enum": ["list", "start", "stop"] }, "id": text }),
            &["action"]
        )
    ])
}

const WRONG: &str = "Unknown tool or missing required arguments.";

fn text(input: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    match input.get(key) {
        None => Ok(None),
        Some(Value::String(text)) if !text.contains('\0') => Ok(Some(text.clone())),
        Some(_) => Err(WRONG.into()),
    }
}

fn required(input: &Map<String, Value>, key: &str) -> Result<String, String> {
    text(input, key)?
        .filter(|text| !text.is_empty())
        .ok_or_else(|| WRONG.into())
}

fn whole(input: &Map<String, Value>, key: &str, most: u64) -> Result<Option<u64>, String> {
    input.get(key).map_or(Ok(None), |value| {
        value
            .as_u64()
            .filter(|n| (1..=most).contains(n))
            .map(Some)
            .ok_or_else(|| WRONG.into())
    })
}

/// Maps a validated tool call to the words of `dawsha http`.
pub fn request_args(name: &str, input: &Value) -> Result<Vec<String>, String> {
    let input = input.as_object().ok_or(WRONG)?;
    let allowed: &[&str] = match name {
        "http_list" | "http_envs" => &[],
        "http_run_request" => &["path", "env", "variables"],
        "http_send" => &["request", "env", "headers", "data", "variables"],
        "http_last_response" => &["count"],
        "http_run_collection" => &["path", "env", "iterations", "dataFile"],
        "http_mock" => &["action", "id"],
        _ => return Err(WRONG.into()),
    };
    if input.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(WRONG.into());
    }
    let mut words = match name {
        "http_list" => vec!["list".into()],
        "http_envs" => vec!["envs".into()],
        "http_run_request" => vec!["run".into(), required(input, "path")?],
        "http_send" => vec!["send".into(), required(input, "request")?],
        "http_last_response" => {
            let count = whole(input, "count", 100)?.unwrap_or(1);
            vec!["last".into(), count.to_string()]
        }
        "http_run_collection" => vec!["runner".into(), required(input, "path")?],
        _ => {
            let action = required(input, "action")?;
            if !["list", "start", "stop"].contains(&action.as_str()) {
                return Err(WRONG.into());
            }
            let mut words = vec!["mock".into(), action];
            words.extend(text(input, "id")?);
            words
        }
    };
    // `--key=value` keeps a value that starts with dashes from being read as another option.
    let mut option = |key: &str, value: String| words.push(format!("--{key}={value}"));
    if let Some(env) = text(input, "env")? {
        option("env", env);
    }
    if let Some(n) = whole(input, "iterations", MAX_ITERATIONS)? {
        option("iterations", n.to_string());
    }
    for key in ["dataFile", "data"] {
        if let Some(value) = text(input, key)? {
            option("data", value);
        }
    }
    if let Some(headers) = input.get("headers") {
        for header in headers.as_array().ok_or(WRONG)? {
            option("header", header.as_str().ok_or(WRONG)?.to_owned());
        }
    }
    if let Some(variables) = input.get("variables") {
        for (key, value) in variables.as_object().ok_or(WRONG)? {
            if key.contains('=') {
                return Err(WRONG.into());
            }
            option("var", format!("{key}={}", value.as_str().ok_or(WRONG)?));
        }
    }
    words.insert(0, "http".into());
    Ok(words)
}

/// Serves MCP JSON-RPC requests over stdio and calls `send` only for validated HTTP tools.
pub fn serve_stdio<R, W, F>(input: R, output: W, send: F) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    let server = Server {
        name: "dawsha-http",
        tools,
        request_args,
    };
    serve(input, output, send, &server)
}
