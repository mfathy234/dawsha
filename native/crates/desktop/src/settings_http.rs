//! Electron's `http` settings that agent requests are judged by. Imports never touch them.

use dawsha_http::agent::{AgentAccess, AgentSettings};
use serde_json::{json, Value};

const BODY_CAP_MAX: u64 = 100 * 1024 * 1024;

/// Reads the saved object; a value that is not understood keeps its default.
pub(crate) fn parse(value: &Value, warnings: &mut Vec<String>) -> AgentSettings {
    let mut settings = AgentSettings::default();
    let Some(object) = value.as_object() else {
        warnings.push("http must be an object".into());
        return settings;
    };
    if let Some(access) = object.get("agentAccess") {
        match access.as_str().and_then(AgentAccess::from_id) {
            Some(access) => settings.access = access,
            None => warnings.push("http.agentAccess is not a known choice".into()),
        }
    }
    if let Some(trusted) = object
        .get("trustedWriteEnvironments")
        .and_then(Value::as_array)
    {
        settings.trusted = trusted
            .iter()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .collect();
    }
    if let Some(cap) = object.get("bodyCapBytes").and_then(Value::as_u64) {
        settings.body_cap =
            usize::try_from(cap.clamp(1024, BODY_CAP_MAX)).unwrap_or(settings.body_cap);
    }
    settings
}

pub(crate) fn to_json(settings: &AgentSettings) -> Value {
    json!({
        "agentAccess": settings.access.id(),
        "trustedWriteEnvironments": settings.trusted,
        "bodyCapBytes": settings.body_cap,
    })
}
