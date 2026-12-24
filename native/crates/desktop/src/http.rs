//! The window's HTTP client for the accounts service: one request at a time, with the timeout each request asks for.

use dawsha_accounts::{HttpMethod, HttpReply, HttpRequest, HttpSend};
use std::time::Duration;

/// Sends the accounts service's requests with ureq.
pub struct UreqSend;

impl HttpSend for UreqSend {
    fn send(&self, request: &HttpRequest) -> Option<HttpReply> {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(request.timeout_ms))
            .build();
        let mut call = match request.method {
            HttpMethod::Get => agent.get(&request.url),
            HttpMethod::Post => agent.post(&request.url),
        };
        for (name, value) in &request.headers {
            call = call.set(name, value);
        }
        let result = match &request.body {
            Some(body) => call.send_string(body),
            None => call.call(),
        };
        let response = match result {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(_)) => return None,
        };
        let status = response.status();
        let body = response
            .into_string()
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok());
        Some(HttpReply { status, body })
    }
}
