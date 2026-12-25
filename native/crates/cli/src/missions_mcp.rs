//! Reusable JSON-RPC stdio transport and argument validation for the missions MCP tools.

use std::io::{self, BufRead, Read, Write};

use serde_json::{json, Value};

/// Maximum inline mission document length, measured as UTF-16 code units like Dawsha 1.
pub const DOCUMENT_MAX_CHARS: usize = 64_000;
/// Maximum UTF-8 bytes in an inline mission document.
pub const DOCUMENT_MAX_BYTES: usize = 128_000;

fn tools() -> Value {
    json!([
        {
            "name": "missions_list",
            "description": "List the missions of this pane's project and their status.",
            "inputSchema": { "type": "object", "properties": {}, "required": [], "additionalProperties": false }
        },
        {
            "name": "missions_status",
            "description": "Show one mission's status and task states.",
            "inputSchema": { "type": "object", "properties": { "id": { "type": "string", "pattern": "^[A-Za-z0-9-]{1,64}$" } }, "required": ["id"], "additionalProperties": false }
        },
        {
            "name": "missions_draft",
            "description": "Save a draft mission for this pane's project from inline Markdown or plain text. It never starts a worker; the person reviews and approves it in Dawsha.",
            "inputSchema": { "type": "object", "properties": { "document": { "type": "string", "minLength": 1, "maxLength": DOCUMENT_MAX_CHARS } }, "required": ["document"], "additionalProperties": false }
        }
    ])
}

/// Maps a validated MCP tool name and object arguments to Dawsha 1 compatible CLI words.
pub fn request_args(name: &str, input: &Value) -> Result<Vec<String>, String> {
    let object = input
        .as_object()
        .ok_or_else(|| "Invalid tool arguments.".to_string())?;
    match name {
        "missions_list" if object.is_empty() => Ok(vec!["missions".into(), "list".into()]),
        "missions_status" if object.keys().all(|key| key == "id") => {
            let id = object
                .get("id")
                .and_then(Value::as_str)
                .filter(|value| {
                    !value.is_empty()
                        && value.len() <= 64
                        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                })
                .ok_or_else(|| "Give a mission id from missions_list.".to_string())?;
            Ok(vec!["missions".into(), "status".into(), id.into()])
        }
        "missions_draft" if object.keys().all(|key| key == "document") => {
            let Some(document) = object.get("document").and_then(Value::as_str) else {
                return Err(format!(
                    "Give a document of 1 to {DOCUMENT_MAX_CHARS} characters and at most {DOCUMENT_MAX_BYTES} UTF-8 bytes."
                ));
            };
            let valid = !document.trim().is_empty()
                && !document.contains('\0')
                && document.encode_utf16().count() <= DOCUMENT_MAX_CHARS
                && document.len() <= DOCUMENT_MAX_BYTES;
            if !valid {
                return Err(format!(
                    "Give a document of 1 to {DOCUMENT_MAX_CHARS} characters and at most {DOCUMENT_MAX_BYTES} UTF-8 bytes."
                ));
            }
            Ok(vec!["missions".into(), "draft".into(), document.into()])
        }
        "missions_list" | "missions_status" | "missions_draft" => {
            Err("Invalid tool arguments.".into())
        }
        _ => Err("Unknown tool.".into()),
    }
}

/// Serves MCP JSON-RPC requests over stdio and calls `send` only for validated mission tools.
pub fn serve_stdio<R, W, F>(input: R, output: W, send: F) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    serve(input, output, send, &SERVER)
}

/// One MCP server: its name, its tools and how a call becomes CLI words.
pub(crate) struct Server {
    pub name: &'static str,
    pub tools: fn() -> Value,
    pub request_args: fn(&str, &Value) -> Result<Vec<String>, String>,
}

const SERVER: Server = Server {
    name: "dawsha-missions",
    tools,
    request_args,
};

pub(crate) fn serve<R, W, F>(input: R, output: W, send: F, server: &Server) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    serve_told(input, output, send, server, || None)
}

/// [`serve`] for a server with words for the whole session, asked when it starts.
pub(crate) fn serve_told<R, W, F>(
    mut input: R,
    mut output: W,
    mut send: F,
    server: &Server,
    mut instructions: impl FnMut() -> Option<String>,
) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    loop {
        let mut bytes = Vec::new();
        let read_limit = u64::try_from(super::MAX_REQUEST_BYTES + 1).map_err(io::Error::other)?;
        let read = input
            .by_ref()
            .take(read_limit)
            .read_until(b'\n', &mut bytes)?;
        if read == 0 {
            return Ok(());
        }
        let response = if bytes.len() > super::MAX_REQUEST_BYTES {
            Some(error(Value::Null, -32602, "Request too large."))
        } else {
            process_line(&bytes, &mut send, server, &mut instructions)
        };
        if let Some(response) = response {
            serde_json::to_writer(&mut output, &response).map_err(io::Error::other)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

fn process_line<F>(
    line: &[u8],
    send: &mut F,
    server: &Server,
    instructions: &mut dyn FnMut() -> Option<String>,
) -> Option<Value>
where
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    let request = match serde_json::from_slice::<Value>(line) {
        Ok(Value::Object(object)) => Value::Object(object),
        _ => return Some(error(Value::Null, -32602, "Invalid MCP request.")),
    };
    let id = request.get("id").cloned();
    let id = id?;
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = request.get("params");
    let result = match method {
        "initialize" => {
            let mut hello = json!({
                "protocolVersion": params.and_then(|p| p.get("protocolVersion")).and_then(Value::as_str).unwrap_or("2024-11-05"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": server.name, "version": "1.0.0" }
            });
            if let Some(text) = instructions() {
                hello["instructions"] = text.into();
            }
            Ok(hello)
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": (server.tools)() })),
        "tools/call" => {
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let arguments = params
                .and_then(|p| p.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            (server.request_args)(name, &arguments).and_then(send).map(|reply| {
                json!({ "content": [{ "type": "text", "text": reply.out }], "isError": !reply.ok })
            })
        }
        _ => return Some(error(id, -32601, "Method not found.")),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(message) => error(id, -32602, &message),
    })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
