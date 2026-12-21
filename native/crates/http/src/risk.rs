//! Describes visible request risks for caller policy decisions.

use serde_json::Value;

/// Risk flags calculated from a resolved request and caller-provided context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestRisk {
    /// Whether the request is saved in the selected collection.
    pub saved: bool,
    /// Whether a secret may be sent.
    pub secret: bool,
    /// Whether the body references a file.
    pub file: bool,
    /// Whether the destination is new to the workspace.
    pub new_host: bool,
}

/// Computes the request risk flags from the supplied known hosts and secrets.
pub fn approval_risk(
    request: &Value,
    saved: bool,
    known_hosts: &[String],
    secrets: &[String],
    uses_secret: bool,
) -> RequestRisk {
    let url = request.get("url").and_then(Value::as_str).unwrap_or("");
    let host = url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase));
    let serialized = request.to_string();
    let body = request.get("body").unwrap_or(&Value::Null);
    let file = body.get("type").and_then(Value::as_str) == Some("binary")
        || body
            .get("fields")
            .and_then(Value::as_array)
            .is_some_and(|rows| {
                rows.iter().any(|row| {
                    row.get("enabled").and_then(Value::as_bool) != Some(false)
                        && row.get("type").and_then(Value::as_str) == Some("file")
                })
            });
    RequestRisk {
        saved,
        secret: uses_secret
            || secrets
                .iter()
                .any(|secret| secret.len() >= 4 && serialized.contains(secret)),
        file,
        new_host: !saved
            && host.is_none_or(|host| {
                !known_hosts
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(&host))
            }),
    }
}
