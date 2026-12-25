//! What is slow: what agents waited for (hooks, checks, servers that start slowly) and what uses the processor now.
//! Only what was really measured is listed.

pub mod checks;
pub mod cpu;
pub mod hook_edit;
pub mod hooks;
pub mod mcp;
pub mod report;
