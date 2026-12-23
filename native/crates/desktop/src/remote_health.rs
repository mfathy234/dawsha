//! Checks the public tunnel against the local remote server health route.

use std::io::Read;
use std::time::Duration;

const HEALTH_PATH: &str = "/dawsha/api/health";
const RESPONSE_LIMIT: u64 = 1024;

/// Returns whether the public route reached this Dawsha remote server.
pub fn probe(origin: &str) -> bool {
    let Some(hostname) = crate::tunnel::tunnel_hostname(origin) else {
        return false;
    };
    let url = format!("https://{hostname}{HEALTH_PATH}");
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .build();
    let response = match agent.get(&url).set("Accept", "application/json").call() {
        Ok(response) => response,
        Err(ureq::Error::Status(_, _)) | Err(ureq::Error::Transport(_)) => return false,
    };
    if response.status() != 200 {
        return false;
    }
    let mut bytes = Vec::new();
    if response
        .into_reader()
        .take(RESPONSE_LIMIT)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return false;
    }
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()
        .is_some_and(|value| value["ok"] == true && value["app"] == "dawsha")
}
