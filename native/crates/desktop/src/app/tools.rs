//! State and local computation for the Tools workspace.

pub mod cleanup;
mod compute;
mod crypto;
mod format;
mod handlers;
mod json;
mod jwt;
mod messages;
mod page;
mod results;
mod saved;
mod state;

pub use format::pretty;
pub use jwt::{request_bearer, resolve_request_token};
pub use messages::ToolsMsg;
pub use page::{ToolPage, ToolPageState};
pub use results::{
    ConverterResult, DiffSummary, JsonToolError, JsonToolResult, KeyActionOutcome, ToolResult,
    UnifiedLine,
};
pub use state::ToolsState;

use crate::app::{App, Msg};
use iced::Task;

/// Applies a Tools action and starts a fresh local computation when needed.
pub fn update(app: &mut App, message: ToolsMsg) -> Task<Msg> {
    handlers::update(app, message)
}
