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
    /// Inline image bytes recorded with this turn, bounded to supported image formats and sizes.
    pub image_data: Vec<std::sync::Arc<[u8]>>,
    /// Image files named by agent log events; the desktop checks these paths before reading.
    pub image_paths: Vec<std::path::PathBuf>,
    /// Readable reasons a named image could not be shown.
    pub image_errors: Vec<String>,
}
