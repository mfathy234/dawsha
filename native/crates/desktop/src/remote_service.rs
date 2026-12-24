//! Owns remote server startup and shutdown away from the window thread.

use crate::remote::RemoteBridge;
use dawsha_remote::{Capabilities, Device, PairingCode, Permissions};
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub(super) const TUNNEL_RETRY_DELAYS: [Duration; 5] = [
    Duration::ZERO,
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(45),
    Duration::from_secs(120),
];

/// Returns the delay before the numbered automatic tunnel retry, or `None` when the schedule ends.
pub fn tunnel_retry_delay(attempt: usize) -> Option<Duration> {
    TUNNEL_RETRY_DELAYS.get(attempt).copied()
}

/// Commands accepted by the remote service worker.
#[derive(Debug, PartialEq, Eq)]
pub enum RemoteCommand {
    /// Starts the loopback server if it is not already running.
    Start,
    /// Stops the server if it is running.
    Stop,
    /// Stops the server and exits its worker thread.
    Shutdown,
    /// Sets the address Cloudflare emails a PIN to, for tunnels opened from now on.
    SetPinEmail(String),
    /// Creates a one-time code while the server is running.
    CreatePairingCode,
    /// Replaces the permissions for paired devices.
    SetCapabilities(Capabilities),
    /// Revokes one paired device.
    RemoveDevice(String),
    /// Sets whether unexpected tunnel exits are retried automatically.
    SetAutoReconnect(bool),
    /// Checks the public tunnel after the window regains focus.
    CheckHealth,
}

/// One phone permission controlled in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemotePermission {
    /// Allow a phone to approve or deny command and edit prompts.
    Commands,
    /// Allow a phone to answer questions and plan prompts.
    Answers,
    /// Allow a phone to send text and terminal input.
    Messages,
    /// Allow a phone to start and stop sessions.
    Sessions,
    /// Allow a phone to read full terminal output.
    FullOutput,
}

/// Bounded state updates from the worker to the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteStatus {
    /// The server is off.
    Off,
    /// The server is listening on this loopback port.
    Running(u16),
    /// A phone-accessible tunnel address is ready.
    TunnelReady(String),
    /// The worker is waiting to retry the remote tunnel.
    Reconnecting { attempt: usize, delay: Duration },
    /// The tunnel stopped and automatic reconnection is disabled or exhausted.
    TunnelDropped(String),
    /// A readable startup or shutdown problem.
    Error(String),
    /// A pairing, permission, or device operation failed while the server stays up.
    Notice(String),
    /// Pairing state, paired devices, and current permissions.
    State {
        /// Active one-time pairing code, if any.
        pairing: Option<PairingCode>,
        /// Devices without token material.
        devices: Vec<Device>,
        /// Current permissions for all paired phones.
        capabilities: Capabilities,
    },
}

/// Starts an idle worker; no socket is opened until it receives `Start`.
pub fn spawn_worker(
    data_dir: PathBuf,
    bridge: RemoteBridge,
) -> (Sender<RemoteCommand>, Receiver<RemoteStatus>) {
    let (commands, statuses, _) = spawn_worker_controlled(
        data_dir,
        bridge,
        Box::<crate::tunnel::CloudflaredTunnel>::default(),
        Permissions::default(),
    );
    (commands, statuses)
}

/// Starts an idle worker with an injected tunnel implementation.
pub fn spawn_worker_with_tunnel(
    data_dir: PathBuf,
    bridge: RemoteBridge,
    tunnel: Box<dyn crate::tunnel::Tunnel>,
) -> (Sender<RemoteCommand>, Receiver<RemoteStatus>) {
    let (commands, statuses, _) =
        spawn_worker_controlled(data_dir, bridge, tunnel, Permissions::default());
    (commands, statuses)
}

/// Starts an idle worker and returns a generation counter used to cancel tunnel setup promptly.
pub fn spawn_worker_controlled(
    data_dir: PathBuf,
    bridge: RemoteBridge,
    tunnel: Box<dyn crate::tunnel::Tunnel>,
    permissions: Permissions,
) -> (
    Sender<RemoteCommand>,
    Receiver<RemoteStatus>,
    Arc<AtomicU64>,
) {
    let (command_tx, command_rx) = mpsc::channel();
    let (status_tx, status_rx) = mpsc::channel();
    let cancellation = Arc::new(AtomicU64::new(0));
    thread::spawn({
        let cancellation = cancellation.clone();
        move || {
            remote_worker::worker(
                data_dir,
                bridge,
                command_rx,
                status_tx,
                tunnel,
                cancellation,
                permissions,
            )
        }
    });
    (command_tx, status_rx, cancellation)
}

mod remote_reachability;
mod remote_storage;
mod remote_worker;

use remote_reachability::{ready_tunnel, ReadyTunnelError};
use remote_storage::send_state;
