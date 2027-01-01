//! Encodes HTTP request bodies and resolves their file inputs.

use serde_json::{json, Value};

const NOT_HERE: &str = if cfg!(target_os = "macos") {
    "Request files must be files on this Mac."
} else {
    "Request files must be files on this PC."
};

pub(crate) fn encode_body(
    body: &Value,
    project_dir: Option<&str>,
    user_files: bool,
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
            let variables_text = body.get("variables").and_then(Value::as_str).unwrap_or("");
            let variables = if variables_text.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str::<Value>(variables_text)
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
            let path = body_file(
                body.get("file").and_then(Value::as_str).unwrap_or(""),
                project_dir,
                user_files,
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
                    let path = body_file(value, project_dir, user_files)?;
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
fn body_file(
    path: &str,
    project: Option<&str>,
    user_files: bool,
) -> Result<std::path::PathBuf, String> {
    if !user_files {
        return resolve_file(path, project);
    }
    let target = std::path::Path::new(project.unwrap_or("")).join(path);
    if path.is_empty() || !dawsha_core::local_path::is_local(&target) {
        return Err(NOT_HERE.to_owned());
    }
    Ok(target)
}

/// Resolves a request body file inside the project folder, following links before checking scope.
pub fn resolve_file(path: &str, project: Option<&str>) -> Result<std::path::PathBuf, String> {
    let project = project
        .ok_or_else(|| "Request files can only be read inside a project folder.".to_owned())?;
    if [project, path]
        .iter()
        .any(|part| !dawsha_core::local_path::is_local(std::path::Path::new(part)))
    {
        return Err(NOT_HERE.to_owned());
    }
    let root = std::fs::canonicalize(project)
        .map_err(|_| "The project folder could not be found.".to_owned())?;
    let target = std::fs::canonicalize(root.join(path))
        .map_err(|_| "That file does not exist inside the project folder.".to_owned())?;
    if target == root || !target.starts_with(&root) {
        return Err("Request files can only be read inside the project folder.".to_owned());
    }
    Ok(target)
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
