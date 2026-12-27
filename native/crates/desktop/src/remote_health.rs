//! Checks the public tunnel against the local remote server health route.

use std::io::Read;
use std::time::Duration;

const HEALTH_PATH: &str = "/dawsha/api/health";
const RESPONSE_LIMIT: u64 = 1024;
/// Where Cloudflare sends a visitor who must first enter the PIN from their email.
const PIN_PAGE: &str = "https://login.trycloudflare.com/";

/// Returns whether the public route reached this Dawsha remote server.
pub fn probe(origin: &str) -> bool {
    let Some(hostname) = crate::tunnel::tunnel_hostname(origin) else {
        return false;
    };
    let url = format!("https://{hostname}{HEALTH_PATH}");
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .redirects(0)
        .build();
    let response = match agent.get(&url).set("Accept", "application/json").call() {
        Ok(response) => response,
        Err(ureq::Error::Status(_, _)) | Err(ureq::Error::Transport(_)) => return false,
    };
    if asks_for_pin(response.status(), response.header("location")) {
        return true;
    }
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

/// Whether the answer is the PIN page: the tunnel is up, and Cloudflare lets nobody past it without the PIN.
pub fn asks_for_pin(status: u16, location: Option<&str>) -> bool {
    status == 302 && location.is_some_and(|to| to.starts_with(PIN_PAGE))
}
