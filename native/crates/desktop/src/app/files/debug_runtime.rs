//! Shared, lazily created run, session, trust and toolchain services.

use super::super::{App, Msg};
use crate::files_ui::FilesMsg;
use dawsha_debug::breakpoints::BreakpointStore;
use dawsha_debug::dap::launcher::{AdapterOpener, ProcessOpener};
use dawsha_debug::model::{DebugEvent, SourceBreakpoint};
use dawsha_debug::run_service::{io::SystemSpawner, PortsPort, RunDeps, RunService};
use dawsha_debug::selected::SelectedStore;
use dawsha_debug::sessions::DebugSessions;
use dawsha_debug::toolchain::{Toolchain, ToolchainOptions, ToolchainService};
use dawsha_debug::trust::TrustStore;
use dawsha_services::dev_port_scan::StopTarget;
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::Notify;

/// The least time between two reads, so a chatty build costs no more than a dozen a second.
const APART: Duration = Duration::from_millis(80);

static EMITTED: Notify = Notify::const_new();

/// One read for the shown `folder`, then one for each batch of events. Nothing runs while the services are silent.
pub(crate) fn events(folder: Option<String>) -> iced::Subscription<Msg> {
    iced::Subscription::run_with(folder, |_| {
        iced::futures::stream::unfold(true, |first| async move {
            if !first {
                EMITTED.notified().await;
                tokio::time::sleep(APART).await;
            }
            Some((Msg::Files(FilesMsg::DebugPoll), false))
        })
    })
}

/// Services shared by every run and debug action in the window.
pub(crate) struct DebugRuntime {
    pub(crate) run: RunService,
    pub(crate) sessions: Arc<DebugSessions>,
    pub(crate) toolchain: Arc<ToolchainService>,
    pub(crate) selected: SelectedStore,
    events: Mutex<mpsc::Receiver<DebugEvent>>,
    /// The newest change asked for each file, so a slower save never overwrites a later one.
    turns: Mutex<HashMap<(String, String), u64>>,
    saving: Mutex<()>,
}

struct SystemPortOwner(Arc<crate::services_ui_runtime::Runtime>);

impl PortsPort for SystemPortOwner {
    fn owner(&self, port: u16) -> Option<dawsha_debug::model::PortOwner> {
        let ports = self.0.ports(false).ok()?;
        let owner = ports.ports.iter().find(|owner| owner.port == port)?;
        Some(dawsha_debug::model::PortOwner {
            pid: owner.pid,
            name: owner.name.clone(),
            started_at: owner.started_at.map(|time| time.to_string()),
        })
    }
    fn stop(&self, pid: u32, port: u16) -> bool {
        let Ok(snapshot) = self.0.ports(true) else {
            return false;
        };
        let Some(owner) = snapshot
            .ports
            .iter()
            .find(|owner| owner.pid == pid && owner.port == port)
        else {
            return false;
        };
        self.0
            .free_port(StopTarget {
                pid,
                port,
                started_at: owner.started_at,
            })
            .is_ok()
    }
}

impl DebugRuntime {
    fn new() -> Arc<Self> {
        let (sender, receiver) = mpsc::channel();
        let emit: Arc<dyn Fn(DebugEvent) + Send + Sync> = Arc::new(move |event| {
            let _ = sender.send(event);
            EMITTED.notify_one();
        });
        let data = dawsha_supervisor::paths::data_dir();
        let store = Arc::new(BreakpointStore::new(data.join("debug-breakpoints.json")));
        let trust = Arc::new(TrustStore::new(data.join("debug-trust.json")));
        let selected = SelectedStore::new(data.join("debug-selected.json"));
        let opener: Arc<dyn AdapterOpener> = Arc::new(ProcessOpener);
        let sessions = Arc::new(DebugSessions::new(Arc::clone(&opener), Arc::clone(&store)));
        let options = ToolchainOptions::new(data.join("debug-toolchains"), Arc::clone(&emit));
        let toolchain = Arc::new(ToolchainService::new(options));
        let port_scanner = Arc::new(crate::services_ui_runtime::Runtime::new());
        let deps = RunDeps {
            emit,
            toolchain: Arc::clone(&toolchain) as Arc<dyn Toolchain>,
            sessions: Arc::clone(&sessions),
            opener,
            ports: Arc::new(SystemPortOwner(Arc::clone(&port_scanner))),
            trust: Some(trust),
            spawner: Arc::new(SystemSpawner),
            killer: Arc::new(dawsha_services::run_launch::kill_run_tree),
            lane: dawsha_debug::build_lane::BuildLane::new(),
            fake_adapter: None,
            early_exit: std::time::Duration::from_millis(120),
        };
        Arc::new(Self {
            run: RunService::new(deps),
            sessions,
            toolchain,
            selected,
            events: Mutex::new(receiver),
            turns: Mutex::default(),
            saving: Mutex::default(),
        })
    }

    pub(crate) fn breakpoint_turn(&self, folder: &str, file: &str) -> u64 {
        let mut turns = self.turns.lock().unwrap_or_else(PoisonError::into_inner);
        let turn = turns
            .entry((folder.to_string(), file.to_string()))
            .or_default();
        *turn += 1;
        *turn
    }

    /// Saves a file's breakpoints and hands them to the live sessions, unless a newer list is already on its way.
    pub(crate) fn save_breakpoints(
        &self,
        folder: &str,
        file: &str,
        items: Vec<SourceBreakpoint>,
        turn: u64,
    ) -> Result<(), String> {
        let _one = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
        let newest = self
            .turns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(folder.to_string(), file.to_string()))
            .copied();
        if newest != Some(turn) {
            return Ok(());
        }
        let saved = self.sessions.set_breakpoints(None, folder, file, items);
        self.sessions.flush();
        saved.map_err(|error| error.to_string())
    }

    /// Constructs the services once, when the panel first needs them.
    pub(crate) fn for_app(app: &mut App) -> Arc<Self> {
        Arc::clone(app.debug_runtime.get_or_insert_with(Self::new))
    }

    /// Drains service events for the next window update.
    pub(crate) fn drain(&self) -> Vec<DebugEvent> {
        self.events
            .lock()
            .map(|events| events.try_iter().collect())
            .unwrap_or_default()
    }
}
