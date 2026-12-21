//! Collection request ordering and compact run records.

use serde_json::Value;
use std::collections::HashSet;

/// Sends collection requests in order for each requested iteration.
pub fn run_collection(
    collection: &Value,
    folder_id: Option<&str>,
    iterations: usize,
    body_cap_bytes: usize,
    project_dir: Option<&str>,
) -> Result<Vec<RunStep>, String> {
    if iterations == 0 || iterations > 10_000 {
        return Err("Collection iterations must be between 1 and 10000.".into());
    }
    let ids = ordered_requests(collection, folder_id)?;
    let requests = collection
        .get("requests")
        .and_then(Value::as_object)
        .ok_or_else(|| "The collection request map is invalid.".to_owned())?;
    let mut steps = Vec::new();
    for iteration in 1..=iterations {
        for request_id in &ids {
            let request = requests
                .get(request_id)
                .ok_or_else(|| "A collection request is missing.".to_owned())?;
            let method = request
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let name = request
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            match crate::send_http(request, body_cap_bytes, project_dir) {
                Ok(response) => steps.push(RunStep {
                    iteration,
                    request_id: request_id.clone(),
                    name,
                    method,
                    status: response
                        .get("status")
                        .and_then(Value::as_u64)
                        .and_then(|status| u16::try_from(status).ok()),
                    error: None,
                }),
                Err(error) => steps.push(RunStep {
                    iteration,
                    request_id: request_id.clone(),
                    name,
                    method,
                    status: None,
                    error: Some(error),
                }),
            }
        }
    }
    Ok(steps)
}

/// One summarized request result from a collection run.
#[derive(Clone, Debug, PartialEq)]
pub struct RunStep {
    /// One-based iteration, or zero for a runner-level error.
    pub iteration: usize,
    /// Saved request id.
    pub request_id: String,
    /// Saved request name.
    pub name: String,
    /// HTTP method.
    pub method: String,
    /// Response status when the send succeeded.
    pub status: Option<u16>,
    /// Error text when the send failed.
    pub error: Option<String>,
}

/// Returns request ids in collection order, recursively visiting the selected folder.
pub fn ordered_requests(
    collection: &Value,
    folder_id: Option<&str>,
) -> Result<Vec<String>, String> {
    let requests = collection
        .get("requests")
        .and_then(Value::as_object)
        .ok_or_else(|| "The collection request map is invalid.".to_owned())?;
    let folders = collection
        .get("folders")
        .and_then(Value::as_object)
        .ok_or_else(|| "The collection folder map is invalid.".to_owned())?;
    let start = if let Some(id) = folder_id {
        folders
            .get(id)
            .and_then(|folder| folder.get("order"))
            .and_then(Value::as_array)
            .ok_or_else(|| "The selected folder was not found.".to_owned())?
    } else {
        collection
            .get("order")
            .and_then(Value::as_array)
            .ok_or_else(|| "The collection order is invalid.".to_owned())?
    };
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    walk(start, requests, folders, &mut seen, &mut result)?;
    Ok(result)
}

fn walk(
    order: &[Value],
    requests: &serde_json::Map<String, Value>,
    folders: &serde_json::Map<String, Value>,
    seen: &mut HashSet<String>,
    result: &mut Vec<String>,
) -> Result<(), String> {
    for item in order {
        let Some(id) = item.as_str() else {
            continue;
        };
        if !seen.insert(id.to_owned()) {
            return Err("The collection contains a cycle or duplicate item.".into());
        }
        if requests.contains_key(id) {
            result.push(id.to_owned());
        } else if let Some(children) = folders
            .get(id)
            .and_then(|folder| folder.get("order"))
            .and_then(Value::as_array)
        {
            walk(children, requests, folders, seen, result)?;
        }
    }
    Ok(())
}
