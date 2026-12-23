//! Dawsha's small local files: shell command history, settings export and import, and layout snapshots.
pub mod clock;
pub mod layout_snapshots;
pub mod settings_transfer;
pub mod shell_history;

mod atomic;
pub use atomic::write_atomic;
