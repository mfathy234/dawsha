//! What agent requests from panes need, shared with the background tasks that answer them: the panes' secrets, whether
//! Mission access is on, the projects and the mission store. Turning access off or closing a pane takes effect at once.

use crate::missions_ui::service::{missions_dir, STORE_FILE};
use crate::missions_ui::Engine;
use crate::pane_secrets::PaneSecrets;
use dawsha_cli::{Reply, Request};
use dawsha_missions::agent_bridge::{
    BridgeHost, CliReply, CliRequest, InventoryError, MissionAgentBridge, PaneCredentials,
    PaneIdentity,
};
use dawsha_missions::inventory::{read_inventory, repo_top, ProjectRef};
use dawsha_missions::planning::Inventory;
use dawsha_missions::view::MissionView;
use dawsha_missions::{MissionStore, Plan};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The facts both sides read.
#[derive(Default)]
pub struct Shared {
    pub panes: PaneSecrets,
    pub access: bool,
    pub projects: Vec<String>,
    pub engine: Option<Engine>,
    /// The mission store's folder; None uses the native data folder.
    pub missions_root: Option<PathBuf>,
}

/// The shared facts as the mission bridge sees them.
#[derive(Clone, Default)]
pub struct Host(Arc<Mutex<Shared>>);

impl Host {
    /// Locks the facts. No lock is held across disk or process work.
    pub fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn store(&self) -> PathBuf {
        let root = self.lock().missions_root.clone();
        root.unwrap_or_else(missions_dir)
    }
}

impl BridgeHost for Host {
    fn authenticate(&self, pane_id: &str, token: &str) -> Option<PaneIdentity> {
        let identity = self.lock().panes.authenticate(pane_id, token)?;
        Some(PaneIdentity {
            pane_id: identity.session.0.to_string(),
            agent: identity.agent.to_string(),
            cwd: PathBuf::from(identity.cwd),
        })
    }

    fn access_enabled(&self) -> bool {
        self.lock().access
    }

    fn projects(&self) -> Vec<ProjectRef> {
        self.lock()
            .projects
            .iter()
            .map(|folder| ProjectRef {
                id: folder.clone(),
                folder: PathBuf::from(folder),
            })
            .collect()
    }

    fn missions(&self) -> Vec<MissionView> {
        let engine = self.lock().engine.clone();
        if let Some(engine) = engine {
            return engine.0.list().unwrap_or_default();
        }
        let file = self.store().join(STORE_FILE);
        if !file.is_file() {
            return Vec::new();
        }
        MissionStore::open(&file)
            .and_then(|store| store.list(&HashSet::new()))
            .unwrap_or_default()
    }

    fn create(&self, plan: Plan) -> Result<String, String> {
        let root = self.store();
        std::fs::create_dir_all(&root)
            .map_err(|e| format!("Could not create the missions folder: {e}"))?;
        MissionStore::open(&root.join(STORE_FILE))?.create(plan)
    }

    fn repo_root(&self, folder: &Path) -> Option<PathBuf> {
        if folder.as_os_str().is_empty() {
            return None;
        }
        repo_top(folder)
    }

    fn inventory(&self, projects: &[ProjectRef], id: &str) -> Result<Inventory, InventoryError> {
        read_inventory(projects, id).map_err(|message| InventoryError {
            message,
            system: false,
        })
    }
}

/// The host and the bridge that holds the per-pane limits.
pub struct AgentHub {
    pub host: Host,
    pub bridge: Arc<MissionAgentBridge<Host>>,
}

impl Default for AgentHub {
    fn default() -> Self {
        let host = Host::default();
        let bridge = Arc::new(MissionAgentBridge::new(host.clone()));
        Self { host, bridge }
    }
}

/// Answers one missions request. Runs git and reads the store: call it off the window's thread.
pub fn answer_missions(bridge: &MissionAgentBridge<Host>, request: Request) -> Reply {
    let reply: CliReply = bridge.handle(&CliRequest {
        args: request.args,
        cwd: PathBuf::from(request.cwd),
        pane: request.pane.map(|pane| PaneCredentials {
            id: pane.id,
            token: pane.token,
        }),
    });
    Reply {
        ok: reply.ok,
        exit: reply.exit,
        out: reply.out,
    }
}
