//! Direct HTTP request execution with timeouts and bounded response reads.

use crate::{apply_auth_for_request, digest_header, validate_request};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;
use std::time::Instant;

/// Sends one HTTP request from the Electron request JSON model.
pub fn send_http(
    request: &Value,
    body_cap_bytes: usize,
    project_dir: Option<&str>,
) -> Result<Value, String> {
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET");
    let url = request.get("url").and_then(Value::as_str).unwrap_or("");
    validate_request(method, url)?;
    if request.get("kind").and_then(Value::as_str) == Some("websocket") {
        return Err("Use a WebSocket connection for WebSocket requests.".into());
    }
    let settings = request.get("settings").cloned().unwrap_or(Value::Null);
    if settings.get("useSystemProxy").and_then(Value::as_bool) == Some(true) {
        return Err("System proxy support is not available in the direct HTTP transport.".into());
    }
    let timeout = settings
        .get("timeoutMs")
        .and_then(Value::as_u64)
        .unwrap_or(30_000)
        .max(1);
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_millis(timeout))
        .redirects(
            if settings.get("followRedirects").and_then(Value::as_bool) == Some(false) {
                0
            } else {
                settings
                    .get("maxRedirects")
                    .and_then(Value::as_u64)
                    .unwrap_or(10)
                    .min(50) as u32
            },
        )
        .build();
    let mut destination = url.to_owned();
    let mut headers = BTreeMap::new();
    if let Some(rows) = request.get("headers").and_then(Value::as_array) {
        for row in rows
            .iter()
            .filter(|row| row.get("enabled").and_then(Value::as_bool) != Some(false))
        {
            if let (Some(key), Some(value)) = (
                row.get("key").and_then(Value::as_str),
                row.get("value").and_then(Value::as_str),
            ) {
                headers.insert(key.to_ascii_lowercase(), value.to_owned());
            }
        }
    }
    if let Some(params) = request.get("params").and_then(Value::as_array) {
        for param in params
            .iter()
            .filter(|row| row.get("enabled").and_then(Value::as_bool) != Some(false))
        {
            if let (Some(key), Some(value)) = (
                param.get("key").and_then(Value::as_str),
                param.get("value").and_then(Value::as_str),
            ) {
                destination.push_str(if destination.contains('?') { "&" } else { "?" });
                destination.push_str(&format!("{}={}", encode(key), encode(value)));
            }
        }
    }
    let actual_method = if request.get("kind").and_then(Value::as_str) == Some("graphql") {
        "POST"
    } else {
        method
    };
    let (body, content_type) =
        encode_body(request.get("body").unwrap_or(&Value::Null), project_dir)?;
    let auth = request.get("auth").unwrap_or(&Value::Null);
    if auth.get("type").and_then(Value::as_str) != Some("digest") {
        apply_auth_for_request(auth, &mut destination, &mut headers, actual_method, &body)?;
    }
    if let Some(content_type) = content_type {
        headers.entry("content-type".into()).or_insert(content_type);
    }
    if !body.is_empty() {
        headers.insert("content-length".into(), body.len().to_string());
    }
    let mut sent_headers = headers
        .iter()
        .map(|(key, value)| json!({"key":key,"value":value,"enabled":true}))
        .collect::<Vec<_>>();
    let sent_preview = String::from_utf8_lossy(&body[..body.len().min(20_000)]).into_owned();
    let start = Instant::now();
    let mut call = agent.request(actual_method, &destination);
    for (key, value) in &headers {
        call = call.set(key, value);
    }
    let response = if body.is_empty() {
        call.call()
    } else {
        call.send_bytes(&body)
    };
    let response = match response {
        Err(ureq::Error::Status(401, response))
            if request
                .get("auth")
                .and_then(|auth| auth.get("type"))
                .and_then(Value::as_str)
                == Some("digest") =>
        {
            let challenge = response
                .header("WWW-Authenticate")
                .ok_or("The server did not provide a Digest challenge.")?;
            let authorization = digest_header(
                request.get("auth").unwrap_or(&Value::Null),
                challenge,
                actual_method,
                &destination,
                &body,
            )?;
            headers.insert("authorization".into(), authorization);
            sent_headers.push(
                json!({"key":"authorization","value":headers.get("authorization"),"enabled":true}),
            );
            let mut retry = agent.request(actual_method, &destination);
            for (key, value) in &headers {
                retry = retry.set(key, value);
            }
            match if body.is_empty() {
                retry.call()
            } else {
                retry.send_bytes(&body)
            } {
                Ok(response) | Err(ureq::Error::Status(_, response)) => response,
                Err(ureq::Error::Transport(error)) => return Err(error.to_string()),
            }
        }
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => {
            return return_response(
                response,
                body_cap_bytes,
                start,
                actual_method,
                &destination,
                sent_headers,
                &sent_preview,
            )
        }
        Err(ureq::Error::Transport(error)) => return Err(error.to_string()),
    };
    return_response(
        response,
        body_cap_bytes,
        start,
        actual_method,
        &destination,
        sent_headers,
        &sent_preview,
    )
}

fn return_response(
    response: ureq::Response,
    cap: usize,
    start: Instant,
    method: &str,
    url: &str,
    sent_headers: Vec<Value>,
    sent_preview: &str,
) -> Result<Value, String> {
    let status = response.status();
    let status_text = response.status_text().to_owned();
    let content_type = response.header("Content-Type").unwrap_or("").to_owned();
    let headers = response
        .headers_names()
        .into_iter()
        .flat_map(|key| {
            response
                .all(&key)
                .into_iter()
                .map(move |value| json!({"key":key,"value":value,"enabled":true}))
        })
        .collect::<Vec<_>>();
    let reader = response.into_reader();
    let is_text = content_type.is_empty()
        || ["text/", "json", "xml", "javascript", "graphql", "svg"]
            .iter()
            .any(|part| content_type.to_ascii_lowercase().contains(part));
    let mut bytes = Vec::new();
    let hard_limit = cap.saturating_mul(10).max(256 * 1024 * 1024);
    reader
        .take((hard_limit.saturating_add(1)) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "The HTTP response body could not be read.".to_owned())?;
    if bytes.len() > hard_limit {
        return Err("The HTTP response body exceeded the size limit.".into());
    }
    let body_text = if is_text && bytes.len() <= cap {
        Some(String::from_utf8_lossy(&bytes).into_owned())
    } else {
        None
    };
    let body_file = if body_text.is_none() {
        let path = std::env::temp_dir().join(format!(
            "dawsha-http-{}-{}.body",
            std::process::id(),
            start.elapsed().as_nanos()
        ));
        std::fs::write(&path, &bytes)
            .map_err(|_| "The HTTP response body file could not be written.".to_owned())?;
        Some(path.to_string_lossy().into_owned())
    } else {
        None
    };
    Ok(
        json!({"status":status,"statusText":status_text,"httpVersion":"1.1","headers":headers,"bodyText":body_text,"bodyFile":body_file,"bodyBytes":bytes.len(),"contentType":content_type,"timing":{"socketMs":0,"dnsMs":0,"tcpMs":0,"tlsMs":0,"ttfbMs":0,"downloadMs":0,"totalMs":start.elapsed().as_secs_f64()*1000.0},"cookies":[],"tests":[],"logs":[],"sent":{"method":method,"url":url,"headers":sent_headers,"bodyPreview":sent_preview}}),
    )
}

fn encode_body(
    body: &Value,
    project_dir: Option<&str>,
) -> Result<(Vec<u8>, Option<String>), String> {
    match body.get("type").and_then(Value::as_str).unwrap_or("none") {
        "none" => Ok((Vec::new(), None)),
        "raw" => {
            let text = body.get("text").and_then(Value::as_str).unwrap_or("");
            let language = body
                .get("language")
                .and_then(Value::as_str)
                .unwrap_or("text");
            let content = match language {
                "json" => "application/json",
                "xml" => "application/xml",
                "html" => "text/html",
                "javascript" => "application/javascript",
                _ => "text/plain",
            };
            Ok((text.as_bytes().to_vec(), Some(content.into())))
        }
        "graphql" => {
            let variables = body.get("variables").and_then(Value::as_str).unwrap_or("");
            let variables = if variables.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str::<Value>(variables)
                    .map_err(|_| "The GraphQL variables are not valid JSON.".to_owned())?
            };
            let value = json!({"query":body.get("query").and_then(Value::as_str).unwrap_or(""),"variables":variables});
            Ok((
                serde_json::to_vec(&value)
                    .map_err(|_| "The GraphQL body is invalid.".to_owned())?,
                Some("application/json".into()),
            ))
        }
        "binary" => {
            let path = resolve_file(
                body.get("file").and_then(Value::as_str).unwrap_or(""),
                project_dir,
            )?;
            Ok((
                std::fs::read(path)
                    .map_err(|_| "The request body file could not be read.".to_owned())?,
                Some("application/octet-stream".into()),
            ))
        }
        "form" => {
            let boundary = format!(
                "----dawsha-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            );
            let mut bytes = Vec::new();
            for field in body
                .get("fields")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|field| field.get("enabled").and_then(Value::as_bool) != Some(false))
            {
                let key = quote_form(field.get("key").and_then(Value::as_str).unwrap_or(""));
                let value = field.get("value").and_then(Value::as_str).unwrap_or("");
                bytes.extend_from_slice(
                    format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"")
                        .as_bytes(),
                );
                if field.get("type").and_then(Value::as_str) == Some("file") {
                    let filename = std::path::Path::new(value)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    bytes.extend_from_slice(
                        format!(
                            "; filename=\"{}\"\r\nContent-Type: application/octet-stream",
                            quote_form(&filename)
                        )
                        .as_bytes(),
                    );
                }
                bytes.extend_from_slice(b"\r\n\r\n");
                if field.get("type").and_then(Value::as_str) == Some("file") {
                    let path = resolve_file(value, project_dir)?;
                    bytes.extend_from_slice(
                        &std::fs::read(path).map_err(|_| {
                            "A multipart request file could not be read.".to_owned()
                        })?,
                    );
                } else {
                    bytes.extend_from_slice(value.as_bytes());
                }
                bytes.extend_from_slice(b"\r\n");
            }
            bytes.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
            Ok((
                bytes,
                Some(format!("multipart/form-data; boundary={boundary}")),
            ))
        }
        "urlencoded" => {
            let rows = body
                .get("fields")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|row| row.get("enabled").and_then(Value::as_bool) != Some(false))
                .filter_map(|row| {
                    Some(format!(
                        "{}={}",
                        encode(row.get("key")?.as_str()?),
                        encode(row.get("value")?.as_str()?)
                    ))
                })
                .collect::<Vec<_>>()
                .join("&");
            Ok((
                rows.into_bytes(),
                Some("application/x-www-form-urlencoded".into()),
            ))
        }
        _ => Err("This request body type is not supported.".into()),
    }
}
fn quote_form(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if matches!(ch, '\r' | '\n' | '"' | '\\') {
                '_'
            } else {
                ch
            }
        })
        .collect()
}
/// Resolves a request body file inside the project folder only, following links first so a link
/// that leaves the project is refused like a plain `..` escape (as Electron's confineToProject does).
pub fn resolve_file(path: &str, project: Option<&str>) -> Result<std::path::PathBuf, String> {
    let Some(project) = project else {
        return Err("Request files can only be read inside a project folder.".to_owned());
    };
    let root = dunce_canonical(std::path::Path::new(project))
        .ok_or_else(|| "The project folder could not be found.".to_owned())?;
    let target = dunce_canonical(&std::path::Path::new(project).join(path))
        .ok_or_else(|| "That file does not exist inside the project folder.".to_owned())?;
    if target == root || !target.starts_with(&root) {
        return Err("Request files can only be read inside the project folder.".to_owned());
    }
    Ok(target)
}

fn dunce_canonical(path: &std::path::Path) -> Option<std::path::PathBuf> {
    std::fs::canonicalize(path).ok()
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}
