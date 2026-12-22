//! What happens after an agent reply: its checks, the files it changed, and the handoff notes for the next agent.

pub mod checkpoint_store;
pub mod checkpoints;
pub mod checks;
pub mod files;
pub mod git;
pub mod handoff;
pub mod handoff_files;
pub mod paths;
pub mod process;
pub mod rewind;
pub mod runner;
