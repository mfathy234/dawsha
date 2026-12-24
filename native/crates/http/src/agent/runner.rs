//! `http runner` and `http mock`: a collection run that answers with its id at once, and changes to mock servers.

use super::args::{find_folder, request_paths, Action};
use super::resolve::workspace_secrets;
use super::resolve::{rows, text};
use super::secrets::literal_secrets;
use super::send::{fresh_id, now_millis, Exchange};
use super::{
    confine, fail, AgentAccess, AgentHost, Approval, Caller, Fail, HttpAgentBridge, Mask, Secret,
    DATA_FILE_MAX,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

const RUNS_PER_PANE: usize = 2;
const STORED_STEPS: usize = 500;

struct Run {
    run_id: String,
    caller: Caller,
    token: String,
    workspace: Value,
    collection_id: String,
    collection_name: String,
    folder_name: Value,
    environment_id: Option<String>,
    requests: Vec<Value>,
    data: Vec<BTreeMap<String, String>>,
    iterations: usize,
}

impl<H: AgentHost> HttpAgentBridge<H> {
    pub(super) fn runner(
        self: &Arc<Self>,
        action: &Action,
        caller: &Caller,
        secret: &Secret<'_>,
        workspace: Value,
    ) -> Result<Value, Fail> {
        let environment_id = self.environment(caller, &workspace, action.environment.as_deref())?;
        let first = action.target.split('/').next().unwrap_or("");
        let collection = rows(&workspace, "collections")
            .find(|c| text(c, "id") == action.target || text(c, "name") == first)
            .ok_or_else(|| fail("bad_request", "Collection not found. Run dawsha http list."))?;
        let folder = find_folder(collection, &action.target)
            .ok_or_else(|| fail("bad_request", "Folder not found. Run dawsha http list."))?;
        let folder_name = folder
            .as_deref()
            .map_or(Value::Null, |id| collection["folders"][id]["name"].clone());
        let requests = request_paths(collection, folder.as_deref())
            .into_iter()
            .map(|saved| saved.request.clone())
            .collect();
        let data = match &action.data_file {
            Some(file) => {
                data_rows(caller, file).map_err(|message| fail("bad_request", message))?
            }
            None => Vec::new(),
        };
        let run_id = fresh_id("run");
        let run = Run {
            run_id: run_id.clone(),
            caller: caller.clone(),
            token: secret.token.to_string(),
            collection_id: text(collection, "id").to_string(),
            collection_name: text(collection, "name").to_string(),
            folder_name,
            environment_id,
            requests,
            data,
            iterations: action.iterations,
            workspace,
        };
        {
            let mut memory = self.memory();
            let running = memory.runs.entry(caller.pane_id.clone()).or_default();
            if *running >= RUNS_PER_PANE {
                return Err(fail(
                    "rate_limited",
                    "Wait for this pane's running collections to finish.",
                ));
            }
            *running += 1;
        }
        let bridge = self.clone();
        std::thread::spawn(move || {
            bridge.run(&run);
            if let Some(running) = bridge.memory().runs.get_mut(&run.caller.pane_id) {
                *running = running.saturating_sub(1);
            }
        });
        Ok(json!({ "runId": run_id }))
    }

    /// Every step passes the same checks as a single send, the run stops at the first failure, and
    /// what ran is kept among the past runs under the agent's name. No script runs.
    fn run(&self, run: &Run) {
        let started = now_millis();
        let secret = Secret {
            id: &run.caller.pane_id,
            token: &run.token,
        };
        let cancelled = self.host.cancel_flag(&run.caller.pane_id);
        let mut steps = Vec::new();
        let (mut completed, mut failed) = (0_usize, 0_usize);
        'iterations: for iteration in 0..run.iterations {
            let variables = run
                .data
                .get(iteration % run.data.len().max(1))
                .cloned()
                .unwrap_or_default();
            for request in &run.requests {
                if cancelled.load(Ordering::Relaxed) || self.authorize(&secret).is_err() {
                    break 'iterations;
                }
                let exchange = Exchange {
                    workspace: &run.workspace,
                    collection_id: Some(run.collection_id.clone()),
                    environment_id: run.environment_id.clone(),
                    request: request.clone(),
                    variables: variables.clone(),
                    curl_secret: false,
                    run_id: Some(&run.run_id),
                };
                let result = self.exchange(&run.caller, &secret, &exchange);
                let mut step = json!({"iteration": iteration + 1, "requestId": request["id"],
                    "name": request["name"], "method": request["method"], "status": null,
                    "totalMs": null, "tests": []});
                let passed = match &result {
                    Ok(response) => {
                        step["status"] = response["status"].clone();
                        step["totalMs"] = response["timing"]["totalMs"].clone();
                        response["status"].as_u64().is_some_and(|s| s < 400)
                    }
                    Err(error) => {
                        step["error"] = json!(error.message);
                        false
                    }
                };
                completed += 1;
                failed += usize::from(!passed);
                if steps.len() < STORED_STEPS {
                    steps.push(step);
                }
                if !passed {
                    break 'iterations;
                }
            }
        }
        let mut secrets = workspace_secrets(&run.workspace);
        secrets.extend(run.requests.iter().flat_map(literal_secrets));
        let record = json!({"runId": run.run_id, "at": started,
            "collectionId": run.collection_id, "collectionName": run.collection_name,
            "folderName": run.folder_name, "environmentName": null,
            "caller": {"kind": "agent", "paneId": run.caller.pane_id,
                "agent": run.caller.agent, "title": run.caller.agent},
            "iterations": run.iterations,
            "progress": {"runId": run.run_id, "done": true,
                "total": run.iterations.saturating_mul(run.requests.len()),
                "completed": completed, "passed": 0, "failed": failed, "steps": steps}});
        self.host
            .record_run(&run.caller.project, Mask::new(&secrets).value(&record));
    }

    pub(super) fn mock(
        &self,
        action: &Action,
        caller: &Caller,
        secret: &Secret<'_>,
        workspace: &Value,
    ) -> Result<Value, Fail> {
        let mocks = self.host.mocks(&caller.project, workspace);
        if action.mock_action == "list" {
            return Ok(Value::Array(mocks));
        }
        let mock = mocks
            .iter()
            .find(|m| text(m, "id") == action.target || text(m, "name") == action.target)
            .ok_or_else(|| fail("bad_request", "Mock not found. Run dawsha http mock list."))?;
        let denied = || {
            fail(
                "denied",
                "Mock server changes require approval from the person.",
            )
        };
        match self.host.settings().access {
            AgentAccess::Off => return Err(denied()),
            AgentAccess::NeverAsk => {}
            AgentAccess::AskAll | AgentAccess::AskWrites => {
                let approval = Approval {
                    pane_id: caller.pane_id.clone(),
                    agent: caller.agent.clone(),
                    project: caller.project.clone(),
                    environment_id: None,
                    environment_name: "No environment".into(),
                    method: "POST".into(),
                    url: format!("http://127.0.0.1:{}/{}", mock["port"], action.mock_action),
                    body_preview: String::new(),
                    request_name: None,
                };
                if !self.host.approve(approval) {
                    return Err(denied());
                }
            }
        }
        self.authorize(secret)?;
        let start = action.mock_action == "start";
        let done = self
            .host
            .set_mock(&caller.project, text(mock, "id"), start)
            .map_err(|message| fail("other", message))?;
        Ok(if start {
            done
        } else {
            json!({"stopped": mock["id"]})
        })
    }
}

fn data_rows(caller: &Caller, file: &str) -> Result<Vec<BTreeMap<String, String>>, String> {
    let path = confine(&caller.root, file)?;
    let unreadable = || "The runner data file could not be read.".to_string();
    if std::fs::metadata(&path).map_err(|_| unreadable())?.len() > DATA_FILE_MAX {
        return Err("The runner data file is too large.".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|_| unreadable())?;
    let json = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    crate::parse_data(&text, json)
}
