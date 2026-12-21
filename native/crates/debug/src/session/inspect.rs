//! Stack frames, scopes, variables and evaluate (session.ts: framesOf, stack, scopes, variables, evaluate).

use dawsha_services::ServiceError;
use serde_json::{json, Value};

use super::{DebugSession, LinkHandle};
use crate::dap::paths::to_repo_path;
use crate::model::{
    EvalResult, ScopeInfo, StackFrameInfo, StackPage, VariableInfo, VariablePage, FRAMES_PER_PAGE,
    VARIABLES_PER_PAGE,
};
use crate::protocol::EvalContext;
use crate::values::cap_value;
use crate::DebugResult;

fn text(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn number(value: Option<&Value>) -> i64 {
    value.and_then(Value::as_i64).unwrap_or(0)
}

fn frame_of(root: &str, frame: &Value) -> StackFrameInfo {
    let path = frame
        .get("source")
        .and_then(|source| source.get("path"))
        .and_then(Value::as_str);
    let file = path.map(|absolute| to_repo_path(root, absolute));
    let external = path.is_some_and(|absolute| file.as_deref() == Some(absolute));
    StackFrameInfo {
        id: number(frame.get("id")),
        name: text(frame.get("name")),
        file,
        line: number(frame.get("line")),
        column: number(frame.get("column")),
        external,
    }
}

/// `list.slice(from, to)` as JavaScript does it: bounds are clamped, never negative.
fn js_slice(list: Vec<Value>, from: i64, to: i64) -> Vec<Value> {
    let len = i64::try_from(list.len()).unwrap_or(i64::MAX);
    let start = from.clamp(0, len);
    let end = to.clamp(start, len);
    list.into_iter()
        .skip(usize::try_from(start).unwrap_or(0))
        .take(usize::try_from(end - start).unwrap_or(0))
        .collect()
}

impl DebugSession {
    /// One page of frames of `thread` on `link`.
    pub(crate) fn frames_of(
        &self,
        link: &LinkHandle,
        thread: i64,
        start: i64,
        levels: i64,
    ) -> DebugResult<StackPage> {
        let body = link
            .client
            .request(
                "stackTrace",
                Some(json!({ "threadId": thread, "startFrame": start, "levels": levels })),
            )
            .map_err(ServiceError::new)?;
        let list: Vec<Value> = body
            .get("stackFrames")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let root = self.core.request.root.clone();
        let frames: Vec<StackFrameInfo> = list.iter().map(|frame| frame_of(&root, frame)).collect();
        let count = i64::try_from(frames.len()).unwrap_or(i64::MAX);
        let total = body
            .get("totalFrames")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| start + count + i64::from(count == levels));
        Ok(StackPage { frames, total })
    }

    /// The first page of the stack, or an empty one when nothing is running.
    pub fn stack(&self, start: i64) -> DebugResult<StackPage> {
        match self.target() {
            None => Ok(StackPage {
                frames: Vec::new(),
                total: 0,
            }),
            Some((link, thread)) => {
                self.frames_of(&link, thread.unwrap_or(1), start, FRAMES_PER_PAGE as i64)
            }
        }
    }

    /// The scopes of one stack frame.
    pub fn scopes(&self, frame_id: i64) -> DebugResult<Vec<ScopeInfo>> {
        let (link, _) = self.need()?;
        let body = link
            .client
            .request("scopes", Some(json!({ "frameId": frame_id })))
            .map_err(ServiceError::new)?;
        let scopes = body
            .get("scopes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(scopes
            .iter()
            .map(|scope| ScopeInfo {
                name: text(scope.get("name")),
                reference: number(scope.get("variablesReference")),
                expensive: scope
                    .get("expensive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
            .collect())
    }

    /// One page of variables of a scope or an expandable value.
    pub fn variables(&self, reference: i64, start: i64) -> DebugResult<VariablePage> {
        let (link, _) = self.need()?;
        let count = VARIABLES_PER_PAGE as i64;
        let body = link
            .client
            .request(
                "variables",
                Some(
                    json!({ "variablesReference": reference, "start": start, "count": count + 1 }),
                ),
            )
            .map_err(ServiceError::new)?;
        let mut list: Vec<Value> = body
            .get("variables")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if i64::try_from(list.len()).unwrap_or(i64::MAX) > count + 1 {
            self.lock().expand_flat.insert(reference);
        }
        if self.lock().expand_flat.contains(&reference) {
            list = js_slice(list, start, start + count + 1);
        }
        let has_more = i64::try_from(list.len()).unwrap_or(i64::MAX) > count;
        let items = list
            .iter()
            .take(usize::try_from(count).unwrap_or(0))
            .map(|entry| {
                let capped = cap_value(&text(entry.get("value")));
                VariableInfo {
                    name: text(entry.get("name")),
                    value: capped.value,
                    type_name: entry
                        .get("type")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    reference: number(entry.get("variablesReference")),
                    truncated: capped.truncated,
                }
            })
            .collect();
        Ok(VariablePage { items, has_more })
    }

    /// Evaluates an expression in a frame. A failure is returned as the result's error, not raised.
    pub fn evaluate(
        &self,
        frame_id: Option<i64>,
        expression: &str,
        context: EvalContext,
    ) -> EvalResult {
        let answer = self.need().and_then(|(link, _)| {
            let mut args = json!({ "expression": expression, "context": context.as_dap() });
            if let (Some(frame), Some(object)) = (frame_id, args.as_object_mut()) {
                object.insert("frameId".to_string(), json!(frame));
            }
            link.client
                .request("evaluate", Some(args))
                .map_err(ServiceError::new)
        });
        match answer {
            Ok(body) => {
                let capped = cap_value(&text(body.get("result")));
                EvalResult {
                    value: capped.value,
                    type_name: body.get("type").and_then(Value::as_str).map(str::to_string),
                    reference: number(body.get("variablesReference")),
                    truncated: capped.truncated,
                    error: None,
                }
            }
            Err(error) => EvalResult {
                value: String::new(),
                type_name: None,
                reference: 0,
                truncated: false,
                error: Some(error.message().to_string()),
            },
        }
    }
}
