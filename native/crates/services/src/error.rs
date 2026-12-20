//! The error type shared by the services crate: a plain sentence a user can read.

use std::fmt;

/// A failure with a message that is safe to show in the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceError {
    message: String,
    missing: bool,
}

impl ServiceError {
    /// Wraps a user-readable message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            missing: false,
        }
    }

    /// The message to show the user.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// True when the failure is a file or folder that does not exist.
    pub fn is_missing(&self) -> bool {
        self.missing
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ServiceError {}

impl From<std::io::Error> for ServiceError {
    fn from(error: std::io::Error) -> Self {
        Self {
            message: error.to_string(),
            missing: error.kind() == std::io::ErrorKind::NotFound,
        }
    }
}

/// Result alias used across the services crate.
pub type ServiceResult<T> = Result<T, ServiceError>;
