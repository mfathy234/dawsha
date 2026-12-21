//! Messages between the UI side and the debug host (protocol.ts), kept so the host can be driven the same way.

use crate::model::{DebugControl, ExceptionFilter, SourceBreakpoint};
use crate::session::DebugLaunchRequest;

/// One operation the host performs for the UI.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum HostRequest {
    Start {
        session_id: String,
        request: DebugLaunchRequest,
    },
    Control {
        session_id: String,
        control: DebugControl,
    },
    SetBreakpoints {
        session_id: Option<String>,
        folder: String,
        file: String,
        items: Vec<SourceBreakpoint>,
    },
    SetExceptions {
        session_id: Option<String>,
        filters: Vec<ExceptionFilter>,
    },
    Stack {
        session_id: String,
        start: i64,
    },
    Scopes {
        session_id: String,
        frame_id: i64,
    },
    Variables {
        session_id: String,
        reference: i64,
        start: i64,
    },
    Evaluate {
        session_id: String,
        frame_id: Option<i64>,
        expression: String,
        context: EvalContext,
    },
    Close {
        session_id: String,
    },
    CloseAll,
}

/// Where an expression is evaluated from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvalContext {
    Watch,
    Repl,
    Hover,
}

impl EvalContext {
    /// The DAP `context` value.
    pub fn as_dap(self) -> &'static str {
        match self {
            EvalContext::Watch => "watch",
            EvalContext::Repl => "repl",
            EvalContext::Hover => "hover",
        }
    }
}

/// Names of the operations, as the UI validates them.
pub const HOST_OPS: [&str; 10] = [
    "start",
    "control",
    "setBreakpoints",
    "setExceptions",
    "stack",
    "scopes",
    "variables",
    "evaluate",
    "close",
    "closeAll",
];
