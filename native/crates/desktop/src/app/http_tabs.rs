//! Saves and restores each open HTTP request tab.

use super::*;

pub(super) fn tabs_value(state: &HttpState) -> Value {
    let mut rows = Vec::new();
    for id in &state.open_requests {
        if state.request_tab_id.as_deref() == Some(id) {
            rows.push(json!({
                "id":id,
                "collectionId":state.collection_id,
                "isNew":state.request_is_new,
                "editorText":state.editor.text(),
                "section":request_section_name(state.request_tab),
                "sectionText":state.section_editor.text(),
                "scriptText":state.script_editor.text(),
                "scriptPhase":state.script_phase,
                "response":state.response,
                "responseSection":response_section_name(state.response_tab),
                "responseRaw":state.response_raw,
                "dirty":state.request_is_dirty
            }));
        } else if let Some(tab) = state.request_tabs.get(id) {
            rows.push(request_tab_value(id, tab));
        }
    }
    json!({"tabs":rows,"activeId":state.request_tab_id})
}

pub(super) fn request_tab_value(id: &str, tab: &RequestTabState) -> Value {
    json!({
        "id":id,
        "collectionId":tab.collection_id,
        "isNew":tab.is_new,
        "editorText":tab.editor_text,
        "section":request_section_name(tab.section),
        "sectionText":tab.section_text,
        "scriptText":tab.script_text,
        "scriptPhase":tab.script_phase,
        "response":tab.response,
        "responseSection":response_section_name(tab.response_tab),
        "responseRaw":tab.response_raw,
        "dirty":tab.dirty
    })
}

pub(super) fn restore_tabs(state: &mut HttpState, saved: &Value) {
    state.request_tabs.clear();
    state.open_requests.clear();
    let Some(rows) = saved.get("tabs").and_then(Value::as_array) else {
        crate::app::http_editor::select_first_request(state);
        return;
    };
    for row in rows {
        let (Some(id), Some(collection_id)) = (
            row.get("id").and_then(Value::as_str),
            row.get("collectionId").and_then(Value::as_str),
        ) else {
            continue;
        };
        // An unsaved draft of a collection that was never written moves to the first one.
        let is_new = row.get("isNew").and_then(Value::as_bool).unwrap_or(false);
        let collections = state
            .workspace
            .as_ref()
            .and_then(|workspace| workspace["collections"].as_array());
        let collection_id = match collections {
            Some(all) if all.iter().any(|item| item["id"] == collection_id) => {
                collection_id.to_owned()
            }
            Some(all) if is_new => match all.first().and_then(|item| item["id"].as_str()) {
                Some(first) => first.to_owned(),
                None => continue,
            },
            _ => continue,
        };
        let collection_id = collection_id.as_str();
        let editor_text = row
            .get("editorText")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| row.get("draft").map(Value::to_string))
            .unwrap_or_else(|| "{}".to_owned());
        let dirty = row.get("dirty").and_then(Value::as_bool).unwrap_or(is_new);
        let mut script_text = row
            .get("scriptText")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let script_phase = row
            .get("scriptPhase")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // A tab without edits shows the file as it is now, not as it was when the tab was saved.
        let mut editor_text = editor_text;
        if !dirty && !is_new {
            let Some(request) = state
                .workspace
                .as_ref()
                .and_then(|workspace| saved_request(workspace, collection_id, id))
            else {
                continue;
            };
            editor_text = request.to_string();
            script_text = script_of(request, script_phase);
        }
        state.request_tabs.insert(
            id.to_owned(),
            RequestTabState {
                collection_id: collection_id.to_owned(),
                is_new,
                editor_text,
                section: parse_request_section(row.get("section").and_then(Value::as_str)),
                section_text: row
                    .get("sectionText")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                script_text,
                script_phase,
                response: row.get("response").cloned(),
                response_tab: parse_response_section(
                    row.get("responseSection").and_then(Value::as_str),
                ),
                response_raw: row
                    .get("responseRaw")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                dirty,
            },
        );
        state.open_requests.push(id.to_owned());
    }
    let active = saved
        .get("activeId")
        .and_then(Value::as_str)
        .filter(|id| state.request_tabs.contains_key(*id))
        .map(str::to_owned)
        .or_else(|| state.open_requests.first().cloned());
    if let Some(id) = active {
        crate::app::http_editor::select_request(state, &id);
    } else {
        crate::app::http_editor::select_first_request(state);
    }
}

pub(super) fn request_section_name(section: RequestSection) -> &'static str {
    match section {
        RequestSection::Params => "params",
        RequestSection::Authorization => "authorization",
        RequestSection::Headers => "headers",
        RequestSection::Body => "body",
        RequestSection::Scripts => "scripts",
        RequestSection::Settings => "settings",
        RequestSection::History => "history",
    }
}

pub(super) fn parse_request_section(section: Option<&str>) -> RequestSection {
    match section {
        Some("authorization") => RequestSection::Authorization,
        Some("headers") => RequestSection::Headers,
        Some("body") => RequestSection::Body,
        Some("scripts") => RequestSection::Scripts,
        Some("settings") => RequestSection::Settings,
        Some("history") => RequestSection::History,
        _ => RequestSection::Params,
    }
}

pub(super) fn response_section_name(section: ResponseSection) -> &'static str {
    match section {
        ResponseSection::Body => "body",
        ResponseSection::Cookies => "cookies",
        ResponseSection::Headers => "headers",
        ResponseSection::Tests => "tests",
        ResponseSection::Timing => "timing",
        ResponseSection::Request => "request",
        ResponseSection::Diff => "diff",
    }
}

pub(super) fn parse_response_section(section: Option<&str>) -> ResponseSection {
    match section {
        Some("cookies") => ResponseSection::Cookies,
        Some("headers") => ResponseSection::Headers,
        Some("tests") => ResponseSection::Tests,
        Some("timing") => ResponseSection::Timing,
        Some("request") => ResponseSection::Request,
        Some("diff") => ResponseSection::Diff,
        _ => ResponseSection::Body,
    }
}

pub(super) fn saved_request<'a>(
    workspace: &'a Value,
    collection_id: &str,
    id: &str,
) -> Option<&'a Value> {
    workspace["collections"]
        .as_array()?
        .iter()
        .find(|collection| collection["id"] == collection_id)?["requests"]
        .get(id)
}

pub(super) fn script_of(request: &Value, pre: bool) -> String {
    let key = if pre { "preRequest" } else { "postResponse" };
    request["scripts"][key].as_str().unwrap_or("").to_owned()
}
