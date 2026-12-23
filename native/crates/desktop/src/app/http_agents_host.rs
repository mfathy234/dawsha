//! What the agent bridge reads from and asks of the window. It is called off the window's thread and shares only the
//! facts and the waiting approvals with it.

use super::super::machine_state_lock;
use crate::app::agent_hub::Host;
use crate::secrets::WindowsSecretStore;
use dawsha_http::agent::{AgentHost, AgentSettings, Approval, PaneIdentity};
use dawsha_http::{MockServer, MockServers};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Electron's `APPROVAL_TIMEOUT_MS`.
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(120);
/// Waiting requests of one pane; further ones are refused.
const WAITING_PER_PANE: usize = 5;

/// The facts the window keeps current.
#[derive(Default)]
pub struct Facts {
    pub settings: AgentSettings,
    /// The folder the HTTP screen is on, and what is active and running there.
    pub window_folder: Option<String>,
    pub window_environment: Option<String>,
    pub window_mock: Option<(Arc<MockServers>, MockServer)>,
    /// Where the machine file and secrets are; None uses the native data folder.
    pub data_folder: Option<PathBuf>,
}

/// One request waiting for Allow or Deny.
#[derive(Clone)]
pub struct Pending {
    pub id: u64,
    pub approval: Approval,
    answer: Sender<bool>,
}

type RunningMock = (Arc<MockServers>, MockServer);

/// What the window and the request threads share.
#[derive(Default)]
pub struct Hub {
    facts: Mutex<Facts>,
    waiting: Mutex<Vec<Pending>>,
    cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Mocks agents started, by project folder and mock id.
    mocks: Mutex<HashMap<(String, String), RunningMock>>,
    /// History entries the window has not shown yet.
    history: Mutex<Vec<(String, Value)>>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hub {
    pub fn facts(&self) -> MutexGuard<'_, Facts> {
        lock(&self.facts)
    }

    pub fn waiting(&self) -> Vec<Pending> {
        lock(&self.waiting).clone()
    }

    /// The oldest waiting request and how many wait in all.
    pub fn front(&self) -> Option<(Pending, usize)> {
        let waiting = lock(&self.waiting);
        waiting.first().map(|first| (first.clone(), waiting.len()))
    }

    /// Answers one waiting request once. An id that is no longer waiting does nothing.
    pub fn answer(&self, id: u64, allow: bool) -> bool {
        let mut waiting = lock(&self.waiting);
        let Some(at) = waiting.iter().position(|pending| pending.id == id) else {
            return false;
        };
        let _ = waiting.remove(at).answer.send(allow);
        true
    }

    /// Denies and stops everything of one pane.
    pub fn close_pane(&self, pane_id: &str) {
        if let Some(flag) = lock(&self.cancels).remove(pane_id) {
            flag.store(true, Ordering::Relaxed);
        }
        lock(&self.waiting).retain(|pending| {
            let keep = pending.approval.pane_id != pane_id;
            if !keep {
                let _ = pending.answer.send(false);
            }
            keep
        });
    }

    /// Denies and stops everything, when access is turned off or the window closes.
    pub fn close_all(&self) {
        for (_, flag) in lock(&self.cancels).drain() {
            flag.store(true, Ordering::Relaxed);
        }
        for pending in lock(&self.waiting).drain(..) {
            let _ = pending.answer.send(false);
        }
        for ((_, id), (manager, _)) in lock(&self.mocks).drain() {
            let _ = manager.stop(&id);
        }
    }

    /// The new entries of the workspace of `folder`; the others are already in their own files.
    pub fn take_history(&self, folder: Option<&str>) -> Vec<Value> {
        std::mem::take(&mut *lock(&self.history))
            .into_iter()
            .filter(|(project, _)| folder.is_some_and(|folder| same_folder(folder, project)))
            .map(|(_, entry)| entry)
            .collect()
    }
}

/// The bridge's view of the window.
#[derive(Clone)]
pub struct WindowHost {
    pub hub: Arc<Hub>,
    pub panes: Host,
}

fn same_folder(a: &str, b: &str) -> bool {
    let resolved = |path: &str| {
        dawsha_core::local_path::is_local(Path::new(path))
            .then(|| std::fs::canonicalize(path).ok())
            .flatten()
    };
    resolved(a).is_some_and(|a| Some(a) == resolved(b))
}

impl WindowHost {
    fn files(&self, project: &str) -> (PathBuf, WindowsSecretStore) {
        let data = self.hub.facts().data_folder.clone();
        let data = data.unwrap_or_else(dawsha_supervisor::paths::data_dir);
        (
            dawsha_http::machine_file(&data, Some(project)),
            WindowsSecretStore::new(data.join("secrets")),
        )
    }

    fn machine_state(&self, project: &str) -> Result<Value, String> {
        let (machine, store) = self.files(project);
        let _writer = machine_state_lock()?;
        dawsha_http::load_machine_state(&machine, &store)
    }

    fn window_is_on(&self, project: &str) -> bool {
        let folder = self.hub.facts().window_folder.clone();
        folder.is_some_and(|folder| same_folder(&folder, project))
    }
}

impl AgentHost for WindowHost {
    fn authenticate(&self, pane_id: &str, token: &str) -> Option<PaneIdentity> {
        let identity = self.panes.lock().panes.authenticate(pane_id, token)?;
        Some(PaneIdentity {
            pane_id: identity.session.0.to_string(),
            agent: identity.agent.to_string(),
            cwd: identity.cwd,
        })
    }

    fn settings(&self) -> AgentSettings {
        self.hub.facts().settings.clone()
    }

    fn load_workspace(&self, project: &str) -> Result<Value, String> {
        let (machine, store) = self.files(project);
        let scoped = dawsha_http::WorkspaceSecrets::new(&store, Some(project));
        let _writer = machine_state_lock()?;
        let root = dawsha_http::workspace_root(Some(project));
        dawsha_http::load_workspace_with_secrets(&root, &machine, &store, &scoped)
    }

    fn active_environment(&self, project: &str) -> Option<String> {
        if !self.window_is_on(project) {
            return None;
        }
        self.hub.facts().window_environment.clone()
    }

    fn approve(&self, approval: Approval) -> bool {
        let (answer, answered) = channel();
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        {
            let mut waiting = lock(&self.hub.waiting);
            let of_pane = waiting
                .iter()
                .filter(|p| p.approval.pane_id == approval.pane_id)
                .count();
            // Checked under the queue's lock, so access turned off cannot leave one waiting.
            let off = self.hub.facts().settings.access == dawsha_http::agent::AgentAccess::Off;
            if off || of_pane >= WAITING_PER_PANE {
                return false;
            }
            waiting.push(Pending {
                id,
                approval,
                answer,
            });
        }
        let allowed = answered.recv_timeout(APPROVAL_TIMEOUT);
        lock(&self.hub.waiting).retain(|pending| pending.id != id);
        allowed.unwrap_or(false)
    }

    fn cancel_flag(&self, pane_id: &str) -> Arc<AtomicBool> {
        lock(&self.hub.cancels)
            .entry(pane_id.to_owned())
            .or_default()
            .clone()
    }

    fn record(&self, project: &str, entry: Value) {
        let (machine, store) = self.files(project);
        if let Ok(_writer) = machine_state_lock() {
            if let Ok(mut state) = dawsha_http::load_machine_state(&machine, &store) {
                if let Some(history) = state["history"].as_array_mut() {
                    history.insert(0, entry.clone());
                    history.truncate(self.settings().history_limit);
                    // A history that cannot be written must not fail a request already sent.
                    let _ = dawsha_http::save_machine_state(&machine, &state, &store);
                }
            }
        }
        lock(&self.hub.history).push((project.to_owned(), entry));
    }

    fn record_run(&self, project: &str, record: Value) {
        let (machine, store) = self.files(project);
        if let Ok(_writer) = machine_state_lock() {
            if let Ok(mut state) = dawsha_http::load_machine_state(&machine, &store) {
                dawsha_http::keep_run(&mut state, record, &[], self.settings().history_limit);
                // A run that cannot be kept must not fail the requests already sent.
                let _ = dawsha_http::save_machine_state(&machine, &state, &store);
            }
        }
    }

    fn mocks(&self, project: &str, workspace: &Value) -> Vec<Value> {
        let collections: Vec<&str> = workspace["collections"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["id"].as_str())
            .collect();
        let row = |m: &MockServer, running: bool| {
            json!({"id": m.id, "name": m.name, "collectionId": m.collection_id, "port": m.port,
                "delayMs": m.delay_ms, "running": running})
        };
        let mut found: Vec<Value> = lock(&self.hub.mocks)
            .iter()
            .filter(|((folder, _), _)| folder == project)
            .map(|((_, id), (manager, mock))| row(mock, manager.is_running(id)))
            .collect();
        if self.window_is_on(project) {
            if let Some((manager, mock)) = &self.hub.facts().window_mock {
                found.push(row(mock, manager.is_running(&mock.id)));
            }
        }
        let saved = self.machine_state(project).unwrap_or_default();
        for mock in saved["mocks"].as_array().into_iter().flatten() {
            let ours = mock["collectionId"]
                .as_str()
                .is_some_and(|id| collections.contains(&id));
            if ours && !found.iter().any(|m| m["id"] == mock["id"]) {
                let mut mock = mock.clone();
                mock["running"] = Value::Bool(false);
                found.push(mock);
            }
        }
        found
    }

    fn set_mock(&self, project: &str, id: &str, start: bool) -> Result<Value, String> {
        let key = (project.to_owned(), id.to_owned());
        if !start {
            if let Some((manager, _)) = lock(&self.hub.mocks).remove(&key) {
                manager.stop(id)?;
            } else if let Some((manager, mock)) = &self.hub.facts().window_mock {
                if mock.id == id {
                    manager.stop(id)?;
                }
            }
            return Ok(Value::Null);
        }
        let workspace = self.load_workspace(project)?;
        let mock = self
            .mocks(project, &workspace)
            .into_iter()
            .find(|m| m["id"] == id)
            .ok_or("Mock not found. Run dawsha http mock list.")?;
        if mock["running"] == true {
            return Ok(mock);
        }
        let collection = workspace["collections"]
            .as_array()
            .and_then(|all| all.iter().find(|c| c["id"] == mock["collectionId"]))
            .cloned()
            .ok_or("The mock's collection is unavailable.")?;
        let collection_id = mock["collectionId"].as_str().unwrap_or("").to_owned();
        let manager = Arc::new(MockServers::new(move |_| Ok(collection.clone()), |_, _| {}));
        let started = manager.start(MockServer {
            id: id.to_owned(),
            name: mock["name"].as_str().unwrap_or("Mock").to_owned(),
            collection_id,
            port: mock["port"]
                .as_u64()
                .and_then(|p| p.try_into().ok())
                .unwrap_or(0),
            delay_ms: mock["delayMs"].as_u64().unwrap_or(0),
            running: false,
        })?;
        let reply = json!({"id": started.id, "name": started.name, "collectionId": started.collection_id,
            "port": started.port, "delayMs": started.delay_ms, "running": true});
        lock(&self.hub.mocks).insert(key, (manager, started));
        Ok(reply)
    }
}
