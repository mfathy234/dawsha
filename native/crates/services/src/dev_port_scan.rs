//! The dev-port scanner: reads the listeners and the process table, caches the answer, and stops a port's owner only when that owner is still the process the user confirmed.

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use dawsha_winsafe::listening_tcp;

use crate::dev_ports::{
    build_dev_ports, conflicts_of, host_of, lineage_of, merge_listeners, note_wish, stoppable,
    BuildInput, DevPort, Listener, PortConflict, PortWish, PtyRoot, WISH_TTL_MS,
};
use crate::error::{ServiceError, ServiceResult};
#[cfg(windows)]
use crate::local_command::{LocalCommands, SystemCommands};
use crate::process_sample::TableRow;
use crate::process_table::read_native_table;
use crate::run_processes::PortRoot;

/// The message when the owner changed between the list and the confirmed stop.
pub const PROCESS_CHANGED: &str = "That process has changed, refresh and try again.";
/// The message when a stop request names something that cannot be a process.
pub const INVALID_REQUEST: &str = "Invalid request.";
/// The message when the listeners or the process table cannot be read.
pub const READ_FAILED: &str = if cfg!(target_os = "macos") {
    "macOS did not let Dawsha read the open ports."
} else {
    "Windows did not let Dawsha read the open ports."
};
/// How long a scan result is reused.
pub const CACHE_MS: i64 = 2000;
/// How long the process table is reused before it is read again.
pub const TABLE_MAX_AGE_MS: i64 = 60_000;
/// How long an unknown pid waits before the table is read again.
pub const UNKNOWN_RETRY_MS: i64 = 15_000;
/// The largest pid a stop request may name.
pub const MAX_PID: u32 = 2_147_483_647;

/// One scan: the ports, the conflicts between terminal tabs, and when it ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortsSnapshot {
    pub at: i64,
    pub ports: Vec<DevPort>,
    pub conflicts: Vec<PortConflict>,
}

/// The port the owner confirmed: the process, the port, and the start time the list showed for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopTarget {
    pub pid: u32,
    pub port: u16,
    pub started_at: Option<i64>,
}

/// Ends a process and everything it started.
pub trait TreeKiller {
    /// Stops `pid` and its children.
    fn kill_tree(&self, pid: u32) -> ServiceResult<()>;
}

/// Stops a process tree with `taskkill /T /F` on Windows, and by its list of processes elsewhere.
#[derive(Debug, Default, Clone, Copy)]
pub struct TaskKill;

impl TreeKiller for TaskKill {
    #[cfg(unix)]
    fn kill_tree(&self, pid: u32) -> ServiceResult<()> {
        Ok(dawsha_winsafe::end_tree(pid)?)
    }

    #[cfg(windows)]
    fn kill_tree(&self, pid: u32) -> ServiceResult<()> {
        let args = [
            "/PID".to_string(),
            pid.to_string(),
            "/T".to_string(),
            "/F".to_string(),
        ];
        SystemCommands.run("taskkill", &args).map(|_| ())
    }
}

/// The listeners the system reports, with the owner of each (one row per port and pid). Pid 0 is the system and is left out.
pub fn system_listeners() -> ServiceResult<Vec<Listener>> {
    let sockets = listening_tcp().map_err(ServiceError::new)?;
    let rows: Vec<Listener> = sockets
        .iter()
        .filter(|socket| socket.pid > 0)
        .map(|socket| Listener {
            port: socket.port,
            pid: socket.pid,
            host: host_of(socket.address),
        })
        .collect();
    Ok(merge_listeners(&rows))
}

/// The terminal tabs and the runs that hold dev ports, read at each scan.
pub type Context = Box<dyn Fn() -> (Vec<PtyRoot>, Vec<PortRoot>) + Send + Sync>;

/// Everything the scanner reads from outside: listeners, the process table, the terminal and run roots, the clock and Dawsha's own pids.
pub struct DevPortsDeps {
    pub listeners: Box<dyn Fn() -> ServiceResult<Vec<Listener>> + Send + Sync>,
    pub processes: Box<dyn Fn() -> ServiceResult<Vec<TableRow>> + Send + Sync>,
    pub context: Context,
    pub now: Box<dyn Fn() -> i64 + Send + Sync>,
    pub self_pid: u32,
    pub self_parent_pid: Option<u32>,
}

/// The deps for the running app: the system's listener table, the process table, and the system clock.
pub fn system_deps(self_pid: u32, self_parent_pid: Option<u32>, context: Context) -> DevPortsDeps {
    DevPortsDeps {
        listeners: Box::new(system_listeners),
        processes: Box::new(read_native_table),
        context,
        now: Box::new(now_millis),
        self_pid,
        self_parent_pid,
    }
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[derive(Default)]
struct TableCache {
    at: i64,
    rows: Vec<TableRow>,
    missing: HashSet<u32>,
}

#[derive(Default)]
struct State {
    last: Option<(i64, Result<PortsSnapshot, String>)>,
    table: TableCache,
    wishes: Vec<PortWish>,
}

/// The dev-port reader. Scans never overlap: the state lock is held for each one.
pub struct DevPorts {
    deps: DevPortsDeps,
    state: Mutex<State>,
}

impl DevPorts {
    /// Creates a scanner over the given deps.
    pub fn new(deps: DevPortsDeps) -> Self {
        Self {
            deps,
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The current ports. A cached answer younger than two seconds is reused unless `force` is set.
    pub fn read(&self, force: bool) -> Result<PortsSnapshot, String> {
        let mut state = self.lock();
        let now = (self.deps.now)();
        if !force {
            if let Some((at, result)) = &state.last {
                if now - at < CACHE_MS {
                    return result.clone();
                }
            }
        }
        let result = self.scan(&mut state, false);
        state.last = Some(((self.deps.now)(), result.clone()));
        result
    }

    /// Records that a terminal tab printed a port-in-use message, so a conflict can be shown while the port stays held.
    pub fn note_output(&self, tab_id: &str, output: &str) {
        let mut state = self.lock();
        let now = (self.deps.now)();
        state.wishes = note_wish(&state.wishes, tab_id, output, now);
    }

    fn scan(&self, state: &mut State, fresh_table: bool) -> Result<PortsSnapshot, String> {
        let listeners = (self.deps.listeners)().map_err(|_| READ_FAILED.to_string())?;
        let now = (self.deps.now)();
        let age = now - state.table.at;
        let known: HashSet<u32> = state.table.rows.iter().map(|row| row.pid).collect();
        let unknown: Vec<u32> = listeners
            .iter()
            .map(|listener| listener.pid)
            .filter(|pid| !known.contains(pid))
            .collect();
        let reread = fresh_table
            || age > TABLE_MAX_AGE_MS
            || unknown.iter().any(|pid| !state.table.missing.contains(pid))
            || (!unknown.is_empty() && age >= UNKNOWN_RETRY_MS);
        if reread {
            let rows = (self.deps.processes)().map_err(|_| READ_FAILED.to_string())?;
            let after: HashSet<u32> = rows.iter().map(|row| row.pid).collect();
            let missing = listeners
                .iter()
                .map(|listener| listener.pid)
                .filter(|pid| !after.contains(pid))
                .collect();
            state.table = TableCache {
                at: now,
                rows,
                missing,
            };
        }
        let (roots, runs) = (self.deps.context)();
        let ports = build_dev_ports(&BuildInput {
            listeners: &listeners,
            processes: &state.table.rows,
            roots: &roots,
            runs: &runs,
            self_pid: self.deps.self_pid,
        });
        let at = (self.deps.now)();
        state.wishes.retain(|wish| at - wish.at < WISH_TTL_MS);
        let conflicts = conflicts_of(&state.wishes, &ports, at);
        Ok(PortsSnapshot {
            at,
            ports,
            conflicts,
        })
    }

    /// Stops what holds a port, only when a scan with a freshly read process table still lists that same process (pid and start time) on that port, and it is not Dawsha or one of its ancestors.
    pub fn stop(&self, target: StopTarget, killer: &dyn TreeKiller) -> Result<(), String> {
        if target.pid < 1 || target.pid > MAX_PID || target.port == 0 {
            return Err(INVALID_REQUEST.to_string());
        }
        let mut state = self.lock();
        let snapshot = self.scan(&mut state, true)?;
        let entry = snapshot
            .ports
            .iter()
            .find(|item| item.pid == target.pid && item.port == target.port)
            .ok_or_else(|| "That port is no longer in use.".to_string())?;
        if entry.started_at != target.started_at {
            return Err(PROCESS_CHANGED.to_string());
        }
        let by_pid = state.table.rows.iter().map(|row| (row.pid, row)).collect();
        let mut protected = lineage_of(self.deps.self_pid, &by_pid);
        protected.push(self.deps.self_pid);
        protected.extend(self.deps.self_parent_pid);
        if !stoppable(entry, self.deps.self_pid, &protected) {
            return Err("Dawsha does not stop this process.".to_string());
        }
        killer.kill_tree(entry.pid).map_err(|error| {
            let first = error.message().lines().next().unwrap_or_default();
            format!("Could not stop {}: {first}", entry.name)
        })?;
        state.last = None;
        Ok(())
    }
}
