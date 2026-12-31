//! Collection request ordering and compact run records.

use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Runner controls copied from the collection run configuration.
#[derive(Clone, Debug, Default)]
pub struct RunnerOptions {
    /// Number of collection repetitions.
    pub iterations: usize,
    /// Milliseconds to wait between requests.
    pub delay_ms: u64,
    /// Stop after a failed request or HTTP status at least 400.
    pub stop_on_failure: bool,
    /// Optional CSV or JSON file containing one variable map per iteration.
    pub data_file: Option<std::path::PathBuf>,
}

/// Bounded progress snapshot emitted during a collection run.
#[derive(Clone, Debug, PartialEq)]
pub struct RunProgress {
    /// Finished request count, including steps beyond the storage cap.
    pub completed: usize,
    /// Planned request count.
    pub total: usize,
    /// Stored request results, capped at 500 entries.
    pub steps: Vec<RunStep>,
    /// Passed tests of every finished request.
    pub passed: usize,
    /// Failed tests and failed requests of every finished request.
    pub failed: usize,
    /// Whether the run has stopped.
    pub done: bool,
}

/// Inputs shared by one controlled collection run.
pub struct RunContext<'a> {
    /// Collection JSON to execute.
    pub collection: &'a Value,
    /// Selected folder, or the whole collection when absent.
    pub folder_id: Option<&'a str>,
    /// Explicit ordered request selection, or folder order when absent.
    pub request_ids: Option<&'a [String]>,
    /// Iteration, delay, and data-file settings.
    pub options: &'a RunnerOptions,
    /// Maximum response text bytes.
    pub body_cap_bytes: usize,
    /// Project directory used to resolve relative request files.
    pub project_dir: Option<&'a str>,
    /// Set to stop before the next request.
    pub cancelled: &'a AtomicBool,
}

/// Parses runner CSV or JSON iteration data without accessing user folders implicitly.
pub use crate::run_data::parse_data;

pub fn run_collection_controlled<F>(
    context: RunContext<'_>,
    progress: F,
) -> Result<Vec<RunStep>, String>
where
    F: FnMut(RunProgress),
{
    let (cap, project, cancelled) = (
        context.body_cap_bytes,
        context.project_dir,
        context.cancelled,
    );
    run_collection_with(
        context,
        |request, row| {
            let mut resolved = request.clone();
            replace_json_strings(&mut resolved, row);
            crate::send_http_cancellable(&resolved, cap, project, Some(cancelled))
        },
        progress,
    )
}

/// Runs a collection, leaving each send to the caller, who gets the saved request and its data row.
pub fn run_collection_with<S, F>(
    context: RunContext<'_>,
    mut send: S,
    mut progress: F,
) -> Result<Vec<RunStep>, String>
where
    S: FnMut(&Value, &std::collections::BTreeMap<String, String>) -> Result<Value, String>,
    F: FnMut(RunProgress),
{
    let RunContext {
        collection,
        folder_id,
        request_ids,
        options,
        cancelled,
        ..
    } = context;
    if options.iterations == 0 || options.iterations > 10_000 {
        return Err("Collection iterations must be between 1 and 10000.".into());
    }
    if options.delay_ms > 3_600_000 {
        return Err("Runner delay must not exceed 3600000 milliseconds.".into());
    }
    let allowed = ordered_requests(collection, folder_id)?;
    let ids = request_ids.map_or_else(|| allowed.clone(), |ids| ids.to_vec());
    if ids.iter().any(|id| !allowed.contains(id)) {
        return Err("A runner request is outside the selected folder.".into());
    }
    let rows = if let Some(path) = &options.data_file {
        if !dawsha_core::local_path::is_local(path) {
            return Err(if cfg!(target_os = "macos") {
                "The runner data file must be a file on this Mac."
            } else {
                "The runner data file must be a file on this PC."
            }
            .into());
        }
        let data = std::fs::read_to_string(path)
            .map_err(|_| "The runner data file could not be read.".to_owned())?;
        parse_data(
            &data,
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json")),
        )?
    } else {
        Vec::new()
    };
    let total = options.iterations.saturating_mul(ids.len());
    let mut steps = Vec::new();
    let mut completed = 0;
    let (mut passed_count, mut failed_count) = (0, 0);
    let mut last_emit = Instant::now();
    let requests = collection
        .get("requests")
        .and_then(Value::as_object)
        .ok_or_else(|| "The collection request map is invalid.".to_owned())?;
    'iterations: for iteration in 0..options.iterations {
        for request_id in &ids {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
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
            let row = rows
                .get(iteration % rows.len().max(1))
                .cloned()
                .unwrap_or_default();
            let result = send(request, &row);
            let step = match result {
                Ok(response) => RunStep {
                    iteration: iteration + 1,
                    request_id: request_id.clone(),
                    name,
                    method,
                    status: response
                        .get("status")
                        .and_then(Value::as_u64)
                        .and_then(|value| u16::try_from(value).ok()),
                    error: None,
                    total_ms: response["timing"]["totalMs"].as_f64(),
                    tests: response["tests"].as_array().cloned().unwrap_or_default(),
                },
                Err(error) => RunStep {
                    iteration: iteration + 1,
                    request_id: request_id.clone(),
                    name,
                    method,
                    status: None,
                    error: Some(error),
                    total_ms: None,
                    tests: Vec::new(),
                },
            };
            let tally = step.tally();
            let failed = tally.1 > 0 || step.status.is_some_and(|status| status >= 400);
            passed_count += tally.0;
            failed_count += tally.1;
            completed += 1;
            if steps.len() < 500 {
                steps.push(step);
            }
            if last_emit.elapsed() >= Duration::from_millis(100) {
                progress(RunProgress {
                    completed,
                    total,
                    steps: steps.clone(),
                    passed: passed_count,
                    failed: failed_count,
                    done: false,
                });
                last_emit = Instant::now();
            }
            if failed && options.stop_on_failure {
                break 'iterations;
            }
            if options.delay_ms > 0 {
                let until = Instant::now() + Duration::from_millis(options.delay_ms);
                while Instant::now() < until && !cancelled.load(Ordering::Relaxed) {
                    std::thread::sleep((until - Instant::now()).min(Duration::from_millis(10)));
                }
            }
        }
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
    }
    progress(RunProgress {
        completed,
        total,
        steps: steps.clone(),
        passed: passed_count,
        failed: failed_count,
        done: true,
    });
    Ok(steps)
}

fn replace_json_strings(value: &mut Value, values: &std::collections::BTreeMap<String, String>) {
    match value {
        Value::String(text) => {
            let pairs: Vec<(&str, &str)> = values
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect();
            *text = crate::replace_variables(text, &pairs);
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| replace_json_strings(item, values)),
        Value::Object(items) => items
            .values_mut()
            .for_each(|item| replace_json_strings(item, values)),
        _ => {}
    }
}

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
                    total_ms: response["timing"]["totalMs"].as_f64(),
                    tests: Vec::new(),
                }),
                Err(error) => steps.push(RunStep {
                    iteration,
                    request_id: request_id.clone(),
                    name,
                    method,
                    status: None,
                    error: Some(error),
                    total_ms: None,
                    tests: Vec::new(),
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
    /// Time the request took, when it answered.
    pub total_ms: Option<f64>,
    /// The test results its scripts reported.
    pub tests: Vec<Value>,
}

impl RunStep {
    /// Passed tests, and failed tests or a failed request.
    pub fn tally(&self) -> (usize, usize) {
        let passed = self
            .tests
            .iter()
            .filter(|test| test["passed"].as_bool() == Some(true))
            .count();
        let broken = self.error.is_some()
            || (self.tests.is_empty() && self.status.is_some_and(|s| s >= 400));
        (passed, self.tests.len() - passed + usize::from(broken))
    }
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
