//! Adapter events and child sessions: stops, output, breakpoint verification, and js-debug style `startDebugging` children.

use std::thread;

use dawsha_services::ServiceError;
use serde_json::{json, Value};

use super::{await_launch, initialize_args, launch_request, DebugSession, LinkHandle};
use crate::dap::client::DapEvent;
use crate::dap::paths::to_repo_path;
use crate::model::{BreakpointMark, DebugEvent, OutputCategory, SessionState};
use crate::DebugResult;

fn category_of(name: Option<&str>) -> OutputCategory {
    match name {
        Some("stdout") => OutputCategory::Stdout,
        Some("stderr") => OutputCategory::Stderr,
        Some("important") => OutputCategory::Important,
        _ => OutputCategory::Console,
    }
}

impl DebugSession {
    pub(crate) fn on_event(&self, id: u64, event: DapEvent) {
        let body = &event.body;
        match event.event.as_str() {
            "initialized" => {
                if let Some(gate) = self.gate_of(id) {
                    gate.open();
                }
            }
            "output" => {
                if body.get("category").and_then(Value::as_str) == Some("telemetry") {
                    return;
                }
                let Some(text) = body.get("output").and_then(Value::as_str) else {
                    return;
                };
                self.output(
                    text,
                    category_of(body.get("category").and_then(Value::as_str)),
                );
            }
            "stopped" => self.on_stopped(id, body),
            "continued" => {
                {
                    let mut state = self.lock();
                    state.top = None;
                    state.status = SessionState::Running;
                }
                self.publish();
            }
            "breakpoint" => self.on_breakpoint_event(body),
            "terminated" => {
                if self.is_child(id) {
                    self.child_ended(id);
                } else if !self.has_child() {
                    self.finish();
                }
            }
            _ => {}
        }
    }

    fn gate_of(&self, id: u64) -> Option<std::sync::Arc<super::gate::Gate>> {
        self.lock()
            .links
            .iter()
            .find(|link| link.handle.id == id)
            .map(|link| std::sync::Arc::clone(&link.handle.initialized))
    }

    fn is_child(&self, id: u64) -> bool {
        self.lock()
            .links
            .iter()
            .any(|link| link.handle.id == id && link.handle.child)
    }

    fn has_child(&self) -> bool {
        self.lock().links.iter().any(|link| link.handle.child)
    }

    fn handle_of(&self, id: u64) -> Option<LinkHandle> {
        self.lock()
            .links
            .iter()
            .find(|link| link.handle.id == id)
            .map(|link| link.handle.clone())
    }

    fn on_stopped(&self, id: u64, body: &Value) {
        let reported = body.get("threadId").and_then(Value::as_i64);
        let reason = body
            .get("reason")
            .and_then(Value::as_str)
            .map(str::to_string);
        let description = body
            .get("description")
            .and_then(Value::as_str)
            .or_else(|| body.get("text").and_then(Value::as_str))
            .map(str::to_string);
        let thread = {
            let mut state = self.lock();
            let Some(link) = state.links.iter_mut().find(|link| link.handle.id == id) else {
                return;
            };
            let thread = reported.or(link.thread_id).unwrap_or(1);
            link.thread_id = Some(thread);
            state.reason = reason;
            state.description = description;
            state.expand_flat.clear();
            state.status = SessionState::Paused;
            state.top = None;
            thread
        };
        let top = self
            .handle_of(id)
            .and_then(|handle| self.frames_of(&handle, thread, 0, 1).ok())
            .and_then(|page| page.frames.into_iter().next());
        self.lock().top = top;
        self.publish();
    }

    fn on_breakpoint_event(&self, body: &Value) {
        let Some(breakpoint) = body.get("breakpoint") else {
            return;
        };
        let Some(path) = breakpoint
            .get("source")
            .and_then(|source| source.get("path"))
            .and_then(Value::as_str)
        else {
            return;
        };
        let Some(line) = breakpoint.get("line").and_then(Value::as_u64) else {
            return;
        };
        let message = breakpoint
            .get("message")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_string);
        let root = &self.core.request.root;
        (self.core.deps.emit)(DebugEvent::Breakpoints {
            folder: self.core.request.folder.clone(),
            file: to_repo_path(root, path),
            items: vec![BreakpointMark {
                line: usize::try_from(line).unwrap_or(0),
                verified: breakpoint
                    .get("verified")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                message,
            }],
        });
    }

    /// Opens a child connection for a `startDebugging` request; a failure is written to the app's output.
    pub(crate) fn spawn_child(&self, parent: u64, args: Value) {
        let session = self.clone();
        thread::spawn(move || {
            if let Err(error) = session.start_child(parent, args) {
                session.output(&format!("{}\n", error.message()), OutputCategory::Console);
            }
        });
    }

    fn start_child(&self, parent: u64, args: Value) -> DebugResult<()> {
        let sibling = self
            .handle_of(parent)
            .and_then(|handle| handle.sibling)
            .ok_or_else(|| ServiceError::new("This adapter cannot open child sessions."))?;
        let child = self.attach(sibling()?, true);
        if let Err(error) = self.child_handshake(&child, &args) {
            self.lock().links.retain(|link| link.handle.id != child.id);
            child.client.close();
            return Err(error);
        }
        let publish = {
            let mut state = self.lock();
            if state.status != SessionState::Paused {
                state.status = SessionState::Running;
                true
            } else {
                false
            }
        };
        if publish {
            self.publish();
        }
        Ok(())
    }

    fn child_handshake(&self, child: &LinkHandle, args: &Value) -> DebugResult<()> {
        let caps = child
            .client
            .request(
                "initialize",
                Some(initialize_args(self.core.request.family, false)),
            )
            .map_err(ServiceError::new)?;
        self.set_caps(child.id, caps);
        let command = if args.get("request").and_then(Value::as_str) == Some("launch") {
            "launch"
        } else {
            "attach"
        };
        let begun = launch_request(
            child,
            command,
            args.get("configuration")
                .cloned()
                .unwrap_or_else(|| json!({})),
        );
        child.initialized.wait().map_err(ServiceError::new)?;
        self.configure(child)?;
        await_launch(begun)
    }

    pub(crate) fn child_ended(&self, id: u64) {
        let remaining = {
            let mut state = self.lock();
            state.links.retain(|link| link.handle.id != id);
            state.links.iter().any(|link| link.handle.child)
        };
        if !remaining {
            self.finish();
        }
    }
}
