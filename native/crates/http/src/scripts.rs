//! Runs HTTP scripts inside a bounded JavaScript runtime and mediates script requests.

use rquickjs::{Context, Exception, Runtime};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MEMORY_LIMIT: usize = 48 * 1024 * 1024;
const TIME_LIMIT: Duration = Duration::from_secs(5);
const RUNTIME: &str = include_str!("scripts_runtime.js");
static NEXT_SCRIPT_REQUEST: AtomicU64 = AtomicU64::new(1);

/// JSON values passed into a script run.
#[derive(Clone, Debug)]
pub struct ScriptInput {
    /// Request exposed to the script.
    pub request: Value,
    /// Optional response exposed to post-response scripts.
    pub response: Option<Value>,
    /// Script phase (`pre` or `post`).
    pub phase: String,
    /// Local variables.
    pub variables: BTreeMap<String, String>,
    /// Stable runner data exposed through `pm.iterationData`.
    pub iteration_data: BTreeMap<String, String>,
    /// Environment variables.
    pub environment: BTreeMap<String, String>,
    /// Collection variables.
    pub collection: BTreeMap<String, String>,
    /// Global variables.
    pub globals: BTreeMap<String, String>,
}

/// Script results for tests, logs and changed variables.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptOutput {
    /// Test result objects.
    pub tests: Vec<Value>,
    /// Console log objects.
    pub logs: Vec<Value>,
    /// Updated local variables.
    pub variables: BTreeMap<String, String>,
    /// Updated environment variables.
    pub environment: BTreeMap<String, String>,
    /// Updated collection variables.
    pub collection: BTreeMap<String, String>,
    /// Updated global variables.
    pub globals: BTreeMap<String, String>,
    /// Request after script modifications.
    pub request: Value,
}

/// Executes a script for at most five seconds and mediates up to one hundred requests.
pub fn run_script(
    script: &str,
    input: ScriptInput,
    send: &mut dyn FnMut(Value) -> Result<Value, String>,
) -> Result<ScriptOutput, String> {
    let started = Instant::now();
    let runtime = Runtime::new().map_err(|_| "The script engine could not start.".to_owned())?;
    runtime.set_memory_limit(MEMORY_LIMIT);
    runtime.set_interrupt_handler(Some(Box::new(move || started.elapsed() >= TIME_LIMIT)));
    let context =
        Context::full(&runtime).map_err(|_| "The script engine could not start.".to_owned())?;
    let encoded_input = serde_json::to_string(&input_value(&input))
        .map_err(|_| "Script input could not be encoded.".to_owned())?;
    let encoded_script =
        serde_json::to_string(script).map_err(|_| "Script could not be encoded.".to_owned())?;
    context.with(|ctx| {
        eval_unit(
            &ctx,
            &format!("globalThis.__input = JSON.parse({encoded_input:?})"),
        )
        .map_err(|_| execution_error(started))?;
        eval_unit(&ctx, RUNTIME).map_err(|_| execution_error(started))?;
        eval_script(&ctx, &format!("(0,eval)({encoded_script})"), started)?;
        let mut request_count = 0_usize;
        loop {
            if started.elapsed() >= TIME_LIMIT {
                return Err("Script timed out after 5 seconds".to_owned());
            }
            ctx.drain_jobs()
                .map_err(|_| "Script callback failed or timed out".to_owned())?;
            let state = eval_json(&ctx, "JSON.stringify(__drain())")
                .map_err(|_| "Invalid script output or script timed out".to_owned())?;
            let queue = state
                .get("queue")
                .and_then(Value::as_array)
                .ok_or_else(|| "Invalid script output or script timed out".to_owned())?;
            if queue.len() > 100 || request_count + queue.len() > 100 {
                return Err("Script request limit exceeded".to_owned());
            }
            for job in queue {
                request_count += 1;
                let id = job
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "Invalid script output or script timed out".to_owned())?;
                let value = job
                    .get("value")
                    .cloned()
                    .ok_or_else(|| "Invalid script output or script timed out".to_owned())?;
                let result = match send(script_request(value, &input.request)?) {
                    Ok(response) => json!({"ok":true,"response":response}),
                    Err(message) => json!({"ok":false,"message":message}),
                };
                let encoded_result = serde_json::to_string(&result)
                    .map_err(|_| "Invalid script output or script timed out".to_owned())?;
                let reply = format!("__reply({id}, JSON.parse({encoded_result:?}))");
                eval_unit(&ctx, &reply)
                    .map_err(|_| "Script callback failed or timed out".to_owned())?;
            }
            if state.get("pending").and_then(Value::as_u64) == Some(0) {
                let value = eval_json(&ctx, "JSON.stringify(__result())")
                    .map_err(|_| "Invalid script output or script timed out".to_owned())?;
                let output = decode(value, &input)?;
                validate_file_paths(&output.request, &input.request)?;
                return Ok(output);
            }
        }
    })
}

fn input_value(input: &ScriptInput) -> Value {
    json!({"request":input.request,"response":input.response,"phase":input.phase,"variables":input.variables,"iterationData":input.iteration_data,"environment":input.environment,"collection":input.collection,"globals":input.globals})
}

fn eval_unit<'js>(ctx: &rquickjs::Ctx<'js>, source: &str) -> rquickjs::Result<()> {
    ctx.eval::<(), _>(source)
}

fn eval_script(ctx: &rquickjs::Ctx<'_>, source: &str, started: Instant) -> Result<(), String> {
    match ctx.eval::<(), _>(source) {
        Ok(()) => Ok(()),
        Err(_) => {
            let caught = ctx.catch();
            let message = caught
                .into_object()
                .and_then(Exception::from_object)
                .and_then(|exception| exception.message());
            if message.as_deref() == Some("Script request limit exceeded") {
                Err("Script request limit exceeded".to_owned())
            } else {
                Err(execution_error(started))
            }
        }
    }
}

fn eval_json(ctx: &rquickjs::Ctx<'_>, source: &str) -> Result<Value, ()> {
    let encoded = ctx.eval::<String, _>(source).map_err(|_| ())?;
    serde_json::from_str(&encoded).map_err(|_| ())
}

fn execution_error(started: Instant) -> String {
    if started.elapsed() >= TIME_LIMIT {
        "Script timed out after 5 seconds".to_owned()
    } else {
        "Script execution failed or timed out".to_owned()
    }
}

/// Converts Electron's URL or compact request input into the native HTTP request model.
pub fn script_request(value: Value, original: &Value) -> Result<Value, String> {
    let mut request = original.clone();
    let id = script_request_id();
    if let Some(url) = value.as_str() {
        request["id"] = Value::String(id);
        request["url"] = Value::String(url.to_owned());
        request["method"] = Value::String("GET".to_owned());
        request["params"] = json!([]);
        request["headers"] = json!([]);
        request["auth"] = json!({"type":"none"});
        request["body"] = json!({"type":"none"});
        request["scripts"] = empty_scripts();
        return Ok(request);
    }
    let item = value
        .as_object()
        .ok_or_else(|| "pm.sendRequest expects a URL or request object".to_owned())?;
    let url = item
        .get("url")
        .and_then(Value::as_str)
        .or_else(|| {
            item.get("url")
                .and_then(|url| url.get("raw"))
                .and_then(Value::as_str)
        })
        .unwrap_or("");
    if url.is_empty() {
        return Err("pm.sendRequest requires a URL".to_owned());
    }
    let method = item
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .to_ascii_uppercase();
    if !["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"].contains(&method.as_str()) {
        return Err("Unsupported pm.sendRequest method".to_owned());
    }
    let body = item.get("body").cloned().unwrap_or(Value::Null);
    if body
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| kind == "binary" || kind == "form")
        || body
            .get("mode")
            .and_then(Value::as_str)
            .is_some_and(|mode| mode == "file" || mode == "formdata")
    {
        return Err("Script requests cannot access filesystem files".to_owned());
    }
    request["id"] = Value::String(id);
    request["url"] = Value::String(url.to_owned());
    request["method"] = Value::String(method);
    request["params"] = json!([]);
    request["headers"] = script_headers(item.get("header").or_else(|| item.get("headers")));
    request["auth"] = json!({"type":"none"});
    request["scripts"] = empty_scripts();
    request["body"] = script_body(&body);
    Ok(request)
}

fn empty_scripts() -> Value {
    json!({"preRequest":"","postResponse":""})
}

fn script_headers(value: Option<&Value>) -> Value {
    match value {
        Some(Value::Array(rows)) => Value::Array(
            rows.iter()
                .map(|row| {
                    json!({
                        "key": row.get("key").map(value_string).unwrap_or_default(),
                        "value": row.get("value").map(value_string).unwrap_or_default(),
                        "enabled": row.get("disabled").and_then(Value::as_bool) != Some(true)
                    })
                })
                .collect(),
        ),
        Some(Value::Object(rows)) => Value::Array(
            rows.iter()
                .map(|(key, value)| json!({"key":key,"value":value_string(value),"enabled":true}))
                .collect(),
        ),
        _ => json!([]),
    }
}

fn script_body(body: &Value) -> Value {
    if body.get("mode").and_then(Value::as_str) == Some("raw") {
        return json!({"type":"raw","language":"text","text":body.get("raw").and_then(Value::as_str).unwrap_or("")});
    }
    if body.get("type").is_some() {
        body.clone()
    } else {
        json!({"type":"none"})
    }
}

fn value_string(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string())
}

fn script_request_id() -> String {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let sequence = NEXT_SCRIPT_REQUEST.fetch_add(1, Ordering::Relaxed);
    format!("script-{}-{time}-{sequence}", std::process::id())
}

fn validate_file_paths(output: &Value, original: &Value) -> Result<(), String> {
    let paths = |request: &Value| -> Vec<String> {
        let body = request.get("body").unwrap_or(&Value::Null);
        let mut values = Vec::new();
        if body.get("type").and_then(Value::as_str) == Some("binary") {
            if let Some(path) = body.get("file").and_then(Value::as_str) {
                values.push(path.to_owned());
            }
        }
        if body.get("type").and_then(Value::as_str) == Some("form") {
            if let Some(fields) = body.get("fields").and_then(Value::as_array) {
                values.extend(
                    fields
                        .iter()
                        .filter(|field| field.get("type").and_then(Value::as_str) == Some("file"))
                        .filter_map(|field| {
                            field
                                .get("value")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                        }),
                );
            }
        }
        values
    };
    let allowed = paths(original);
    if paths(output).iter().any(|path| !allowed.contains(path)) {
        return Err("Scripts cannot introduce filesystem file paths".to_owned());
    }
    Ok(())
}

fn decode(value: Value, input: &ScriptInput) -> Result<ScriptOutput, String> {
    let map = value.as_object().ok_or_else(invalid_output)?;
    let tests = map
        .get("tests")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(invalid_output)?;
    let mut logs = map
        .get("logs")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(invalid_output)?;
    let secrets = input
        .variables
        .values()
        .chain(input.environment.values())
        .chain(input.globals.values())
        .chain(input.collection.values())
        .filter(|value| value.len() >= 6)
        .collect::<Vec<_>>();
    for log in &mut logs {
        let text = log.get("text").and_then(Value::as_str).map(str::to_owned);
        if let (Some(text), Some(object)) = (text, log.as_object_mut()) {
            let mut masked = text;
            for secret in &secrets {
                masked = masked.replace(*secret, "••••");
            }
            object.insert("text".into(), Value::String(masked));
        }
    }
    let strings = |key: &str| -> Result<BTreeMap<String, String>, String> {
        serde_json::from_value(map.get(key).cloned().ok_or_else(invalid_output)?)
            .map_err(|_| invalid_output())
    };
    Ok(ScriptOutput {
        tests,
        logs,
        variables: strings("variables")?,
        environment: strings("environment")?,
        collection: strings("collection")?,
        globals: strings("globals")?,
        request: map.get("request").cloned().ok_or_else(invalid_output)?,
    })
}

fn invalid_output() -> String {
    "Invalid script output or script timed out".to_owned()
}
