//! Reads and edits Claude and Codex MCP configuration files safely.

mod claude_json;
mod codex_toml;
mod core;
mod paths;
mod status;

pub use core::*;
pub use paths::*;
pub use status::*;
