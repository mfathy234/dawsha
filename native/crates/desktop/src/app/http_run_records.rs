//! The stored form of a run: kept on this machine, listed, opened and exported.

use super::http_persistence::{machine_state_lock, paths};
use super::{for_project, HttpMsg};
use crate::app::{App, Msg};
use iced::Task;
use serde_json::{json, Value};

/// The stored shape of a run's results, shared with Dawsha 1.
pub(super) fn progress_json(
    run_id: &str,
    steps: &[dawsha_http::RunStep],
    entries: &[Value],
) -> Value {
    let (passed, failed) = steps.iter().fold((0, 0), |sum, step| {
        let one = step.tally();
        (sum.0 + one.0, sum.1 + one.1)
    });
    let rows: Vec<Value> = steps
        .iter()
        .map(|step| {
            let mut row = json!({"iteration":step.iteration,"requestId":step.request_id,
                "name":step.name,"method":step.method,"status":step.status,
                "totalMs":step.total_ms,"tests":step.tests});
            if let Some(error) = &step.error {
                row["error"] = json!(error);
            }
            row
        })
        .collect();
    json!({"runId":run_id,"done":true,"total":entries.len().max(rows.len()),
        "completed":entries.len().max(rows.len()),"passed":passed,"failed":failed,"steps":rows})
}

/// Reads a stored run's results back.
pub(super) fn progress_of(record: &Value) -> dawsha_http::RunProgress {
    let saved = &record["progress"];
    let count = |key: &str| saved[key].as_u64().and_then(|n| n.try_into().ok());
    let steps: Vec<dawsha_http::RunStep> = saved["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|step| dawsha_http::RunStep {
            iteration: step["iteration"].as_u64().unwrap_or(0) as usize,
            request_id: step["requestId"].as_str().unwrap_or("").to_owned(),
            name: step["name"].as_str().unwrap_or("").to_owned(),
            method: step["method"].as_str().unwrap_or("").to_owned(),
            status: step["status"].as_u64().and_then(|n| n.try_into().ok()),
            error: step["error"].as_str().map(str::to_owned),
            total_ms: step["totalMs"].as_f64(),
            tests: step["tests"].as_array().cloned().unwrap_or_default(),
        })
        .collect();
    let (passed, failed) = steps.iter().fold((0, 0), |sum, step| {
        let one = step.tally();
        (sum.0 + one.0, sum.1 + one.1)
    });
    dawsha_http::RunProgress {
        completed: count("completed").unwrap_or(steps.len()),
        total: count("total").unwrap_or(steps.len()),
        passed: count("passed").unwrap_or(passed),
        failed: count("failed").unwrap_or(failed),
        steps,
        done: true,
    }
}

pub(super) fn keep(
    machine: &std::path::Path,
    secrets_dir: std::path::PathBuf,
    record: Value,
    entries: &[Value],
    cookies: &[Value],
    history_limit: usize,
) -> Result<(), String> {
    let store = crate::secrets::WindowsSecretStore::new(secrets_dir);
    let _machine_lock = machine_state_lock()?;
    let mut state = dawsha_http::load_machine_state(machine, &store)?;
    dawsha_http::keep_run(&mut state, record, entries, history_limit);
    state["cookies"] = Value::Array(cookies.to_vec());
    dawsha_http::save_machine_state(machine, &state, &store)
}

pub(super) fn list_runs(app: &App) -> Task<Msg> {
    let (_, machine, secrets_dir) = paths(app);
    let owner = app.http.owner.clone();
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                let store = crate::secrets::WindowsSecretStore::new(secrets_dir);
                let _machine_lock = machine_state_lock()?;
                let state = dawsha_http::load_machine_state(&machine, &store)?;
                Ok(state["runs"].as_array().cloned().unwrap_or_default())
            })
            .join()
            .unwrap_or_else(|_| Err("The past runs could not be read.".to_owned()))
        },
        move |result| Msg::Http(HttpMsg::RunsListed(owner.clone(), result)),
    )
}

/// Saves the shown results where the person chooses.
pub(super) fn export(app: &App) -> Task<Msg> {
    let Some(progress) = app.http.progress.as_ref() else {
        return Task::none();
    };
    let mut document = progress_json(
        app.http
            .viewing
            .as_ref()
            .map_or("", |run| run["runId"].as_str().unwrap_or_default()),
        &progress.steps,
        &[],
    );
    document["passed"] = json!(progress.passed);
    document["failed"] = json!(progress.failed);
    document["total"] = json!(progress.total);
    document["completed"] = json!(progress.completed);
    let asked = app.http.owner.clone();
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Export run results")
                .set_file_name("run-results.json")
                .add_filter("JSON", &["json"])
                .save_file()
                .await
            else {
                return Ok(None);
            };
            let path = file.path().to_path_buf();
            std::thread::spawn(move || {
                dawsha_http::atomic_json(&path, &document)
                    .map(|()| Some("Run results saved.".to_owned()))
            })
            .join()
            .unwrap_or_else(|_| Err("The results could not be saved.".to_owned()))
        },
        move |result| for_project(asked.clone(), HttpMsg::FileSaved(result)),
    )
}
