//! Calls to a server on this PC: no redirects, no proxy, bounded bodies.

use serde_json::Value;
use std::io::Read;
use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

pub(crate) const QUICK: Duration = Duration::from_secs(2);
const MOST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    /// Nothing answers there.
    Unreachable,
    /// Something answered, but not with the answer asked for.
    Unreadable,
}

fn loopback_only(netloc: &str) -> std::io::Result<Vec<SocketAddr>> {
    Ok(netloc
        .to_socket_addrs()?
        .filter(|address| address.ip().is_loopback())
        .collect())
}

fn agent(limit: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(limit)
        .redirects(0)
        .try_proxy_from_env(false)
        .resolver(loopback_only)
        .build()
}

fn read(answer: Result<ureq::Response, ureq::Error>) -> Result<Value, Failure> {
    let response = match answer {
        Ok(response) if response.status() == 200 => response,
        Ok(_) | Err(ureq::Error::Status(..)) => return Err(Failure::Unreadable),
        Err(ureq::Error::Transport(_)) => return Err(Failure::Unreachable),
    };
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MOST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::Unreadable)?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(Failure::Unreadable);
    }
    serde_json::from_slice(&bytes).map_err(|_| Failure::Unreadable)
}

pub(crate) fn get(url: &str) -> Result<Value, Failure> {
    read(agent(QUICK).get(url).call())
}

pub(crate) fn post(url: &str, body: &Value, limit: Duration) -> Result<Value, Failure> {
    read(
        agent(limit)
            .post(url)
            .set("Content-Type", "application/json")
            .send_string(&body.to_string()),
    )
}
