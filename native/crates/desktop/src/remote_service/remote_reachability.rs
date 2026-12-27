//! Quick Tunnel hostname validation and bounded DNS readiness checks.

use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::runtime::Runtime;

const ANSWER_LIMIT: u64 = 16 * 1024;

pub(super) enum ReadyTunnelError {
    Cancelled,
    Failed(String),
}

pub(super) fn ready_tunnel(
    runtime: &Runtime,
    tunnel: &mut dyn crate::tunnel::Tunnel,
    port: u16,
    cancellation: &AtomicU64,
    generation: u64,
) -> Result<String, ReadyTunnelError> {
    if cancellation.load(Ordering::Acquire) != generation {
        return Err(ReadyTunnelError::Cancelled);
    }
    let first = start_patiently(tunnel, port, cancellation, generation)?;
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
    let second = start_patiently(tunnel, port, cancellation, generation)?;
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

/// Opens the tunnel, and tries twice more when Cloudflare gives no link.
fn start_patiently(
    tunnel: &mut dyn crate::tunnel::Tunnel,
    port: u16,
    cancellation: &AtomicU64,
    generation: u64,
) -> Result<String, ReadyTunnelError> {
    for wait in [2, 4] {
        match tunnel.start(port) {
            Err(message) if message == crate::tunnel::NO_LINK => {
                std::thread::sleep(Duration::from_secs(wait));
            }
            settled => return settled.map_err(ReadyTunnelError::Failed),
        }
        if cancellation.load(Ordering::Acquire) != generation {
            return Err(ReadyTunnelError::Cancelled);
        }
    }
    tunnel.start(port).map_err(ReadyTunnelError::Failed)
}

enum HostnameCheck {
    Ready,
    Unreachable,
    Cancelled,
}

/// Asks Cloudflare itself whether the new name exists yet; `None` when it cannot be asked. The address is fixed and
/// only the tunnel's name is sent, which Cloudflare gave out itself.
fn published(hostname: &str) -> Option<bool> {
    let answer = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(3))
        .redirects(0)
        .build()
        .get("https://cloudflare-dns.com/dns-query")
        .query("name", hostname)
        .query("type", "A")
        .set("Accept", "application/dns-json")
        .call()
        .ok()?;
    let mut bytes = Vec::new();
    answer
        .into_reader()
        .take(ANSWER_LIMIT)
        .read_to_end(&mut bytes)
        .ok()?;
    lists_a_name(&bytes)
}

/// Whether a DNS answer in JSON lists an address; `None` when it is no such answer.
fn lists_a_name(bytes: &[u8]) -> Option<bool> {
    let answer = serde_json::from_slice::<serde_json::Value>(bytes).ok()?;
    answer.get("Status")?;
    let found = answer.get("Answer").and_then(serde_json::Value::as_array);
    Some(found.is_some_and(|found| !found.is_empty()))
}

/// Waits until the new name exists before this PC looks it up. A network asked too early remembers for a minute that
/// there is no such name, and the link seems dead that long.
async fn wait_until_published(
    hostname: &str,
    deadline: tokio::time::Instant,
    cancellation: &AtomicU64,
    generation: u64,
) -> HostnameCheck {
    let mut unanswered = 0_u8;
    while cancellation.load(Ordering::Acquire) == generation {
        let name = hostname.to_owned();
        let listed = tokio::task::spawn_blocking(move || published(&name)).await;
        match listed.ok().flatten() {
            Some(true) => return HostnameCheck::Ready,
            Some(false) => unanswered = 0,
            None => unanswered += 1,
        }
        // Where Cloudflare's own service is blocked, this PC's lookup decides.
        if unanswered >= 3 || tokio::time::Instant::now() >= deadline {
            return HostnameCheck::Unreachable;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    HostnameCheck::Cancelled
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
    match wait_until_published(&hostname, deadline, cancellation, generation).await {
        HostnameCheck::Unreachable => {}
        decided => return decided,
    }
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

#[cfg(test)]
mod tests {
    use super::{lists_a_name, start_patiently};
    use std::sync::atomic::AtomicU64;

    struct Flaky(u8);

    impl crate::tunnel::Tunnel for Flaky {
        fn start(&mut self, _port: u16) -> Result<String, String> {
            self.0 += 1;
            match self.0 {
                1 => Err(crate::tunnel::NO_LINK.into()),
                _ => Ok("https://quiet-tree.trycloudflare.com".into()),
            }
        }
        fn stop(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn is_running(&mut self) -> bool {
            false
        }
    }

    #[test]
    fn a_link_cloudflare_did_not_give_at_first_is_asked_for_again() {
        let mut tunnel = Flaky(0);
        assert!(start_patiently(&mut tunnel, 1, &AtomicU64::new(0), 0).is_ok());
        assert_eq!(tunnel.0, 2);
    }

    #[test]
    fn a_name_counts_only_once_cloudflare_lists_an_address() {
        let listed = br#"{"Status":0,"Answer":[{"name":"a.trycloudflare.com","type":1,"data":"104.16.230.132"}]}"#;
        assert_eq!(lists_a_name(listed), Some(true));
        assert_eq!(lists_a_name(br#"{"Status":3,"Authority":[]}"#), Some(false));
        assert_eq!(lists_a_name(b"<html>blocked</html>"), None);
    }
}
