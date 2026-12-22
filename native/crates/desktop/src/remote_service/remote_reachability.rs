//! Quick Tunnel hostname validation and bounded DNS readiness checks.

use super::REMOTE_PORT;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::runtime::Runtime;
pub(super) enum ReadyTunnelError {
    Cancelled,
    Failed(String),
}

pub(super) fn ready_tunnel(
    runtime: &Runtime,
    tunnel: &mut dyn crate::tunnel::Tunnel,
    cancellation: &AtomicU64,
    generation: u64,
) -> Result<String, ReadyTunnelError> {
    if cancellation.load(Ordering::Acquire) != generation {
        return Err(ReadyTunnelError::Cancelled);
    }
    let first = tunnel
        .start(REMOTE_PORT)
        .map_err(ReadyTunnelError::Failed)?;
    match runtime.block_on(hostname_resolves(
        &first,
        Duration::from_secs(45),
        cancellation,
        generation,
    )) {
        HostnameCheck::Ready => return Ok(first),
        HostnameCheck::Cancelled => {
            tunnel.stop().map_err(ReadyTunnelError::Failed)?;
            return Err(ReadyTunnelError::Cancelled);
        }
        HostnameCheck::Unreachable => {}
    }
    if cancellation.load(Ordering::Acquire) != generation {
        tunnel.stop().map_err(ReadyTunnelError::Failed)?;
        return Err(ReadyTunnelError::Cancelled);
    }
    tunnel.stop().map_err(ReadyTunnelError::Failed)?;
    let second = tunnel
        .start(REMOTE_PORT)
        .map_err(ReadyTunnelError::Failed)?;
    match runtime.block_on(hostname_resolves(
        &second,
        Duration::from_secs(90),
        cancellation,
        generation,
    )) {
        HostnameCheck::Ready => Ok(second),
        HostnameCheck::Cancelled => {
            tunnel.stop().map_err(ReadyTunnelError::Failed)?;
            Err(ReadyTunnelError::Cancelled)
        }
        HostnameCheck::Unreachable => {
            let stop_result = tunnel.stop();
            match stop_result {
                Ok(()) => Err(ReadyTunnelError::Failed("The tunnel hostname did not become reachable. Try again or use another network.".to_owned())),
                Err(message) => Err(ReadyTunnelError::Failed(format!("The tunnel hostname did not become reachable. {message}"))),
            }
        }
    }
}

enum HostnameCheck {
    Ready,
    Unreachable,
    Cancelled,
}

async fn hostname_resolves(
    origin: &str,
    window: Duration,
    cancellation: &AtomicU64,
    generation: u64,
) -> HostnameCheck {
    let Some(hostname) = crate::tunnel::tunnel_hostname(origin) else {
        return HostnameCheck::Unreachable;
    };
    let Some(deadline) = tokio::time::Instant::now().checked_add(window) else {
        return HostnameCheck::Unreachable;
    };
    loop {
        if cancellation.load(Ordering::Acquire) != generation {
            return HostnameCheck::Cancelled;
        }
        let lookup = tokio::time::timeout(
            Duration::from_secs(4),
            tokio::net::lookup_host((hostname.as_str(), 443)),
        )
        .await;
        let resolved = match lookup {
            Ok(Ok(mut addresses)) => addresses.next().is_some(),
            Ok(Err(_)) | Err(_) => false,
        };
        if resolved {
            return HostnameCheck::Ready;
        }
        if tokio::time::Instant::now() >= deadline {
            return HostnameCheck::Unreachable;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}
