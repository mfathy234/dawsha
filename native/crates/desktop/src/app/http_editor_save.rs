//! Applies the active request section to its saved request document.

use super::*;

/// Parses the edited request and reports invalid JSON with a user-facing message.
pub(in crate::app) fn edited_request(state: &HttpState) -> Result<Value, String> {
    let mut request = serde_json::from_str(&state.editor.text())
        .map_err(|_| "The request editor must contain valid JSON.".to_owned())?;
    if state.request_tab == RequestSection::History {
        return Ok(request);
    }
    if state.request_tab == RequestSection::Scripts {
        let key = if state.script_phase {
            "preRequest"
        } else {
            "postResponse"
        };
        request["scripts"][key] = Value::String(state.script_editor.text());
        return Ok(request);
    }
    let section = if state.request_tab == RequestSection::Params && state.params_bulk_edit {
        serde_json::json!({})
    } else {
        serde_json::from_str::<Value>(&state.section_editor.text())
            .map_err(|_| "The request section must contain valid data.".to_owned())?
    };
    match state.request_tab {
        RequestSection::Params => {
            if state.params_bulk_edit {
                request["params"] = parse_bulk_params(&state.section_editor.text());
            } else {
                request["params"] = section
                    .get("params")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!([]));
                request["pathVariables"] = section
                    .get("pathVariables")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!([]));
            }
        }
        RequestSection::Authorization => request["auth"] = section,
        RequestSection::Headers => request["headers"] = section,
        RequestSection::Body => request["body"] = section,
        RequestSection::Settings => request["settings"] = section,
        RequestSection::Scripts | RequestSection::History => {}
    }
    Ok(request)
}

fn parse_bulk_params(text: &str) -> Value {
    Value::Array(text.lines().filter_map(|line| {
        let line = line.trim();
        if line.is_empty() { return None; }
        let enabled = !line.starts_with("//");
        let line = line.strip_prefix("//").unwrap_or(line);
        let (key, value) = line.split_once(':').unwrap_or((line, ""));
        Some(serde_json::json!({"key":key.trim(),"value":value.trim(),"description":"","enabled":enabled}))
    }).collect())
}
