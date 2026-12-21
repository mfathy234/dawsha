//! Breakpoints and exception filters sent to the adapter (session.ts: sendBreakpoints, sendExceptions, setBreakpoints, setExceptions).

use dawsha_services::ServiceError;
use serde_json::{json, Value};

use super::{DebugSession, LinkHandle};
use crate::dap::paths::{to_absolute_path, to_repo_path};
use crate::model::{BreakpointMark, DebugEvent, ExceptionFilter, SourceBreakpoint};
use crate::DebugResult;

/// The adapter filter names an exception filter id stands for, in preference order.
fn aliases_of(id: &str) -> &'static [&'static str] {
    match id {
        "all" => &["all", "raised", "thrown"],
        "uncaught" => &["uncaught", "userUnhandled", "user-unhandled", "unhandled"],
        _ => &[],
    }
}

/// The adapter filter for one exception filter, or None when the adapter does not offer it.
fn adapter_filter(id: &str, offered: &[String]) -> Option<String> {
    if offered.is_empty() {
        return Some(id.to_string());
    }
    aliases_of(id)
        .iter()
        .find(|alias| offered.iter().any(|name| name == **alias))
        .map(|alias| alias.to_string())
        .or_else(|| {
            offered
                .iter()
                .any(|name| name == id)
                .then(|| id.to_string())
        })
}

fn breakpoint_json(item: &SourceBreakpoint) -> Value {
    let mut entry = json!({ "line": item.line });
    if let Some(object) = entry.as_object_mut() {
        if let Some(condition) = item.condition.as_ref().filter(|text| !text.is_empty()) {
            object.insert("condition".to_string(), json!(condition));
        }
        if let Some(hit) = item.hit_condition.as_ref().filter(|text| !text.is_empty()) {
            object.insert("hitCondition".to_string(), json!(hit));
        }
        if let Some(message) = item.log_message.as_ref().filter(|text| !text.is_empty()) {
            object.insert("logMessage".to_string(), json!(message));
        }
    }
    entry
}

impl DebugSession {
    pub(crate) fn send_breakpoints(
        &self,
        link: &LinkHandle,
        file: &str,
        items: &[SourceBreakpoint],
    ) -> DebugResult<()> {
        let mut active: Vec<&SourceBreakpoint> = items.iter().filter(|item| item.enabled).collect();
        active.sort_by_key(|item| item.line);
        let root = self.core.request.root.clone();
        let path = to_absolute_path(&root, file);
        let breakpoints: Vec<Value> = active.iter().map(|item| breakpoint_json(item)).collect();
        let body = link
            .client
            .request("setBreakpoints", Some(json!({ "source": { "path": path }, "breakpoints": breakpoints, "sourceModified": false })))
            .map_err(ServiceError::new)?;
        let answers: Vec<Value> = body
            .get("breakpoints")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let marks = active
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let answer = answers.get(index);
                BreakpointMark {
                    line: answer
                        .and_then(|a| a.get("line"))
                        .and_then(Value::as_u64)
                        .and_then(|line| usize::try_from(line).ok())
                        .unwrap_or(item.line),
                    verified: answer
                        .and_then(|a| a.get("verified"))
                        .and_then(Value::as_bool)
                        != Some(false),
                    message: answer
                        .and_then(|a| a.get("message"))
                        .and_then(Value::as_str)
                        .filter(|text| !text.is_empty())
                        .map(str::to_string),
                }
            })
            .collect();
        (self.core.deps.emit)(DebugEvent::Breakpoints {
            folder: self.core.request.folder.clone(),
            file: to_repo_path(&root, &path),
            items: marks,
        });
        Ok(())
    }

    pub(crate) fn send_exceptions(&self, link: &LinkHandle) -> DebugResult<()> {
        let caps = self.caps_of(link.id);
        let offered: Vec<String> = caps
            .get("exceptionBreakpointFilters")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|entry| {
                        entry
                            .get("filter")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let enabled: Vec<String> = self
            .lock()
            .exceptions
            .iter()
            .filter(|entry| entry.enabled)
            .map(|entry| entry.id.clone())
            .collect();
        let filters: Vec<String> = enabled
            .iter()
            .filter_map(|id| adapter_filter(id, &offered))
            .collect();
        link.client
            .request(
                "setExceptionBreakpoints",
                Some(json!({ "filters": filters })),
            )
            .map_err(ServiceError::new)?;
        Ok(())
    }

    /// Saves the breakpoints of one file and sends them to every ready connection. An empty list removes the file.
    pub fn set_breakpoints(&self, file: &str, items: Vec<SourceBreakpoint>) {
        let ready: Vec<LinkHandle> = {
            let mut state = self.lock();
            state.breakpoints.retain(|(name, _)| name != file);
            if !items.is_empty() {
                state.breakpoints.push((file.to_string(), items.clone()));
            }
            state
                .links
                .iter()
                .filter(|link| link.ready)
                .map(|link| link.handle.clone())
                .collect()
        };
        for link in ready {
            let _ = self.send_breakpoints(&link, file, &items);
        }
    }

    /// Replaces the exception filters and sends them to every ready connection.
    pub fn set_exceptions(&self, filters: Vec<ExceptionFilter>) {
        let ready: Vec<LinkHandle> = {
            let mut state = self.lock();
            state.exceptions = filters;
            state
                .links
                .iter()
                .filter(|link| link.ready)
                .map(|link| link.handle.clone())
                .collect()
        };
        for link in ready {
            let _ = self.send_exceptions(&link);
        }
    }
}
