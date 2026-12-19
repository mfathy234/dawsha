//! Module for session ID generation and parsing.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// A unique identifier for a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(pub u64);

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "s-{:016x}", self.0)
    }
}

/// Error type for session ID parsing failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseIdError;

impl fmt::Display for ParseIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid session id")
    }
}

impl Error for ParseIdError {}

impl FromStr for SessionId {
    type Err = ParseIdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if !s.starts_with("s-") || s.len() != 18 {
            return Err(ParseIdError);
        }
        let hex = &s[2..];
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ParseIdError);
        }
        match u64::from_str_radix(hex, 16) {
            Ok(val) if val != 0 => Ok(SessionId(val)),
            _ => Err(ParseIdError),
        }
    }
}

/// A generator for producing sequential session IDs.
pub struct IdGen {
    next_val: u64,
}

impl IdGen {
    /// Creates a new generator starting after the provided ID.
    pub fn starting_after(last: u64) -> Self {
        Self { next_val: last }
    }

    /// Generates the next session ID in the sequence.
    pub fn next_id(&mut self) -> SessionId {
        let val = self.next_val.wrapping_add(1);
        self.next_val = if val == 0 { 1 } else { val };
        SessionId(self.next_val)
    }
}
