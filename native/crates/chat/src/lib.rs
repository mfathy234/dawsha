//! Data helpers for chat transcripts, slash commands, to-do state, and images.

pub mod commands;
pub mod images;
pub mod todo;
pub mod transcript;

/// A plain chat turn extracted from an agent log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    /// Role of the writer: user, assistant, or tool.
    pub role: String,
    /// Visible text for this turn.
    pub text: String,
}
