//! Owns the remote server worker loop and lifecycle commands.

use super::remote_storage::create_auth;
use super::{
    ready_tunnel, send_state, tunnel_retry_delay, ReadyTunnelError, RemoteCommand, RemoteStatus,
    TUNNEL_RETRY_DELAYS,
};
use crate::remote::{self, RemoteBridge};
use dawsha_remote::{Permissions, RemoteAuth, RemoteServer};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
pub(super) fn worker(
    data_dir: PathBuf,
    bridge: RemoteBridge,
    commands: Receiver<RemoteCommand>,
    statuses: Sender<RemoteStatus>,
    mut tunnel: Box<dyn crate::tunnel::Tunnel>,
    cancellation: Arc<AtomicU64>,
    permissions: Permissions,
) {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => {
            let _ = statuses.send(RemoteStatus::Error(
                "Remote access could not start its background service.".to_owned(),
            ));
            return;
        }
    };
    let mut auth: Option<RemoteAuth> = None;
    let mut server: Option<RemoteServer> = None;
    let mut retry_at = None;
    let mut retry_attempt = 0_usize;
    let mut reconnect_exhausted = false;
    let mut auto_reconnect = true;
    let mut public_origin: Option<String> = None;
    let mut last_health_check = std::time::Instant::now();
    let mut health_failures = 0_usize;
    let mut health_recheck_at = None;
    let mut sent_devices = std::time::Instant::now();
    let mut known_devices = Vec::new();
    loop {
        let command = match commands.recv_timeout(Duration::from_millis(250)) {
            Ok(command) => command,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // A phone pairs, signs out and is seen on the server's side; tell the window.
                if let Some(auth) = &auth {
                    let devices = auth.list_devices().unwrap_or_default();
                    let added_or_removed = devices.len() != known_devices.len();
                    let due = sent_devices.elapsed() >= Duration::from_secs(5);
                    if added_or_removed || (due && devices != known_devices) {
                        known_devices = devices;
                        sent_devices = std::time::Instant::now();
                        send_state(auth, &statuses, None);
                    }
                }
                if server.is_some() && retry_at.is_none() && tunnel.is_running() {
                    let check_at = health_recheck_at
                        .unwrap_or_else(|| last_health_check + Duration::from_secs(60));
                    if check_at <= std::time::Instant::now() {
                        let healthy = public_origin
                            .as_deref()
                            .is_some_and(crate::remote_health::probe);
                        last_health_check = std::time::Instant::now();
                        health_recheck_at = None;
                        if healthy {
                            health_failures = 0;
                        } else {
                            health_failures = health_failures.saturating_add(1);
                            if health_failures < 2 {
                                health_recheck_at =
                                    std::time::Instant::now().checked_add(Duration::from_secs(3));
                            } else if auto_reconnect {
                                match tunnel.stop() {
                                    Ok(()) => {
                                        public_origin = None;
                                        retry_attempt = 0;
                                        retry_at = Some(std::time::Instant::now());
                                        reconnect_exhausted = false;
                                        health_failures = 0;
                                        let _ = statuses.send(RemoteStatus::Reconnecting {
                                            attempt: 1,
                                            delay: TUNNEL_RETRY_DELAYS[0],
                                        });
                                    }
                                    Err(message) => {
                                        reconnect_exhausted = true;
                                        public_origin = None;
                                        let _ = statuses.send(RemoteStatus::Error(message));
                                    }
                                }
                            } else {
                                reconnect_exhausted = true;
                                match tunnel.stop() {
                                    Ok(()) => {
                                        public_origin = None;
                                        let _ = statuses.send(RemoteStatus::TunnelDropped(
                                            "The tunnel health check failed twice. Automatic reconnection is off.".to_owned(),
                                        ));
                                    }
                                    Err(message) => {
                                        public_origin = None;
                                        let _ = statuses.send(RemoteStatus::Error(message));
                                    }
                                }
                            }
                        }
                    }
                }
                if server.is_some()
                    && retry_at.is_none()
                    && !reconnect_exhausted
                    && !tunnel.is_running()
                {
                    if auto_reconnect {
                        retry_attempt = 0;
                        retry_at = Some(std::time::Instant::now());
                        let _ = statuses.send(RemoteStatus::Reconnecting {
                            attempt: 1,
                            delay: TUNNEL_RETRY_DELAYS[0],
                        });
                    } else {
                        reconnect_exhausted = true;
                        let _ = statuses.send(RemoteStatus::TunnelDropped(
                            "The tunnel stopped. Automatic reconnection is off.".to_owned(),
                        ));
                    }
                }
                if retry_at.is_some_and(|deadline| deadline <= std::time::Instant::now()) {
                    if let Some(active_server) = &server {
                        // The old address is gone: nothing is answered until the new one is up.
                        active_server.set_tunnel_origin(None);
                    }
                    match tunnel_retry_delay(retry_attempt) {
                        Some(_) => {
                            let generation = cancellation.load(Ordering::Acquire);
                            let port = server.as_ref().map_or(0, |server| server.address.port());
                            let result = ready_tunnel(
                                &runtime,
                                tunnel.as_mut(),
                                port,
                                &cancellation,
                                generation,
                            );
                            match result {
                                Ok(ready_origin) => {
                                    if let Some(active_server) = &server {
                                        active_server.set_tunnel_origin(Some(&ready_origin));
                                    }
                                    retry_at = None;
                                    retry_attempt = 0;
                                    public_origin = Some(ready_origin.clone());
                                    last_health_check = std::time::Instant::now();
                                    health_failures = 0;
                                    health_recheck_at = None;
                                    let _ = statuses.send(RemoteStatus::TunnelReady(ready_origin));
                                    if let Some(active_auth) = &auth {
                                        match active_auth.create_pairing_code() {
                                            Ok(pairing) => {
                                                send_state(active_auth, &statuses, Some(pairing))
                                            }
                                            Err(message) => {
                                                let _ =
                                                    statuses.send(RemoteStatus::Notice(message));
                                            }
                                        }
                                    }
                                }
                                Err(ReadyTunnelError::Cancelled) => continue,
                                Err(ReadyTunnelError::Failed(message)) => {
                                    retry_attempt = retry_attempt.saturating_add(1);
                                    match tunnel_retry_delay(retry_attempt) {
                                        Some(delay) => {
                                            retry_at = std::time::Instant::now().checked_add(delay);
                                            let _ = statuses.send(RemoteStatus::Reconnecting {
                                                attempt: retry_attempt + 1,
                                                delay,
                                            });
                                        }
                                        None => {
                                            retry_at = None;
                                            reconnect_exhausted = true;
                                            let _ = statuses.send(RemoteStatus::Notice(format!(
                                                "Remote tunnel reconnect stopped after five attempts: {message}"
                                            )));
                                        }
                                    }
                                }
                            }
                        }
                        None => {
                            retry_at = None;
                            reconnect_exhausted = true;
                            let _ = statuses.send(RemoteStatus::Notice(
                                "Automatic tunnel reconnect stopped after five attempts. Turn Remote access off and on to try again.".to_owned(),
                            ));
                        }
                    }
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        match command {
            RemoteCommand::Start if server.is_none() => {
                if let Err(message) = tunnel.stop() {
                    let _ = statuses.send(RemoteStatus::Error(message));
                    continue;
                }
                let auth_result = auth.clone().map(Ok).unwrap_or_else(|| {
                    create_auth(&data_dir).map(|auth| auth.with_permissions(permissions.clone()))
                });
                match auth_result {
                    Ok(next_auth) => {
                        auth = Some(next_auth.clone());
                        // Port 0 lets Windows pick a free port, as Electron does.
                        let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
                        match runtime.block_on(RemoteServer::start(
                            address,
                            next_auth.clone(),
                            remote::state(bridge.clone()),
                        )) {
                            Ok(next_server) => {
                                let port = next_server.address.port();
                                let generation = cancellation.load(Ordering::Acquire);
                                match ready_tunnel(
                                    &runtime,
                                    tunnel.as_mut(),
                                    port,
                                    &cancellation,
                                    generation,
                                ) {
                                    Ok(ready_origin) => {
                                        next_server.set_tunnel_origin(Some(&ready_origin));
                                        server = Some(next_server);
                                        retry_at = None;
                                        retry_attempt = 0;
                                        reconnect_exhausted = false;
                                        public_origin = Some(ready_origin.clone());
                                        last_health_check = std::time::Instant::now();
                                        health_failures = 0;
                                        health_recheck_at = None;
                                        let _ = statuses.send(RemoteStatus::Running(port));
                                        let _ =
                                            statuses.send(RemoteStatus::TunnelReady(ready_origin));
                                        match next_auth.create_pairing_code() {
                                            Ok(pairing) => {
                                                send_state(&next_auth, &statuses, Some(pairing))
                                            }
                                            Err(message) => {
                                                let _ =
                                                    statuses.send(RemoteStatus::Notice(message));
                                            }
                                        }
                                    }
                                    Err(ReadyTunnelError::Cancelled) => {
                                        drop(next_server);
                                    }
                                    Err(ReadyTunnelError::Failed(message)) => {
                                        drop(next_server);
                                        let _ = statuses.send(RemoteStatus::Error(message));
                                    }
                                }
                            }
                            Err(message) => {
                                let _ = statuses.send(RemoteStatus::Error(message));
                            }
                        }
                    }
                    Err(message) => {
                        let _ = statuses.send(RemoteStatus::Notice(message));
                    }
                }
            }
            RemoteCommand::Start => {}
            RemoteCommand::Stop => {
                let tunnel_result = tunnel.stop();
                server = None;
                retry_at = None;
                retry_attempt = 0;
                reconnect_exhausted = false;
                public_origin = None;
                health_failures = 0;
                health_recheck_at = None;
                match tunnel_result {
                    Ok(()) => {
                        let _ = statuses.send(RemoteStatus::Off);
                    }
                    Err(message) => {
                        let _ = statuses.send(RemoteStatus::Error(message));
                    }
                }
            }
            RemoteCommand::CreatePairingCode => match auth.as_ref() {
                Some(auth) => match auth.create_pairing_code() {
                    Ok(pairing) => send_state(auth, &statuses, Some(pairing)),
                    Err(message) => {
                        let _ = statuses.send(RemoteStatus::Notice(message));
                    }
                },
                None => {
                    let _ = statuses.send(RemoteStatus::Notice(
                        "Turn on Remote access before creating a pairing code.".to_owned(),
                    ));
                }
            },
            RemoteCommand::SetCapabilities(capabilities) => {
                permissions.set(capabilities);
                if let Some(auth) = &auth {
                    send_state(auth, &statuses, None);
                }
            }
            RemoteCommand::RemoveDevice(id) => match auth.as_ref() {
                Some(auth) if auth.revoke(&id) => send_state(auth, &statuses, None),
                Some(_) => {
                    let _ = statuses.send(RemoteStatus::Notice(
                        "That paired device could not be removed.".to_owned(),
                    ));
                }
                None => {
                    let _ = statuses.send(RemoteStatus::Notice(
                        "Turn on Remote access before removing a paired device.".to_owned(),
                    ));
                }
            },
            RemoteCommand::SetPinEmail(email) => tunnel.set_allowed_email(email),
            RemoteCommand::SetAutoReconnect(enabled) => {
                auto_reconnect = enabled;
                if !enabled && retry_at.is_some() {
                    retry_at = None;
                    reconnect_exhausted = true;
                    let _ = statuses.send(RemoteStatus::TunnelDropped(
                        "The tunnel stopped. Automatic reconnection is off.".to_owned(),
                    ));
                } else if enabled && server.is_some() && !tunnel.is_running() {
                    retry_attempt = 0;
                    reconnect_exhausted = false;
                    retry_at = Some(std::time::Instant::now());
                    let _ = statuses.send(RemoteStatus::Reconnecting {
                        attempt: 1,
                        delay: TUNNEL_RETRY_DELAYS[0],
                    });
                }
            }
            RemoteCommand::CheckHealth => {
                if server.is_some() && public_origin.is_some() && retry_at.is_none() {
                    health_failures = 1;
                    health_recheck_at = Some(std::time::Instant::now());
                }
            }
            RemoteCommand::Shutdown => {
                let tunnel_result = tunnel.stop();
                drop(server.take());
                match tunnel_result {
                    Ok(()) => {
                        let _ = statuses.send(RemoteStatus::Off);
                    }
                    Err(message) => {
                        let _ = statuses.send(RemoteStatus::Error(message));
                    }
                }
                break;
            }
        }
    }
    let _ = tunnel.stop();
}
