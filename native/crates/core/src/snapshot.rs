//! Module for managing screen snapshots and row deltas.

use crate::ids::SessionId;
use crate::style::Run;
use std::error::Error;
use std::fmt;

/// Represents a cursor position in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub row: u16,
    pub col: u16,
}

/// A hyperlink the program printed (OSC 8): `len` characters from character `col` of screen row `row`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRun {
    /// The screen row.
    pub row: u16,
    /// The first character of the row's text the link covers.
    pub col: u16,
    /// How many characters it covers.
    pub len: u16,
    /// The address the program gave. Untrusted: it comes from terminal output.
    pub url: String,
}

/// A full screen snapshot at a specific point in time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub session: SessionId,
    pub generation: u64,
    pub seq: u64,
    pub cols: u16,
    pub rows: u16,
    pub lines: Vec<String>,
    /// Style runs per row, in the same order as `lines`; a missing row is plain text.
    pub styles: Vec<Vec<Run>>,
    pub cursor: Cursor,
}

/// A set of row updates and a new cursor position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delta {
    pub session: SessionId,
    pub generation: u64,
    pub seq: u64,
    pub rows: Vec<(u16, String)>,
    /// Style runs for each entry of `rows`, in the same order; a missing entry is plain text.
    pub styles: Vec<Vec<Run>>,
    pub cursor: Cursor,
}

/// Errors that can occur when applying a delta to a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyError {
    /// The session ID does not match.
    WrongSession,
    /// The generation number does not match.
    WrongGeneration,
    /// The sequence number is out of order.
    OutOfOrder { expected: u64, got: u64 },
    /// A row index in the delta is outside the snapshot bounds.
    RowOutOfRange(u16),
    /// The cursor position in the delta is outside the snapshot bounds.
    CursorOutOfRange,
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApplyError::WrongSession => write!(f, "wrong session"),
            ApplyError::WrongGeneration => write!(f, "wrong generation"),
            ApplyError::OutOfOrder { expected, got } => {
                write!(f, "out of order: expected {}, got {}", expected, got)
            }
            ApplyError::RowOutOfRange(idx) => write!(f, "row out of range: {}", idx),
            ApplyError::CursorOutOfRange => write!(f, "cursor out of range"),
        }
    }
}

impl Error for ApplyError {}

impl Snapshot {
    /// Creates a blank snapshot with empty lines.
    pub fn blank(session: SessionId, generation: u64, cols: u16, rows: u16) -> Self {
        Self {
            session,
            generation,
            seq: 0,
            cols,
            rows,
            lines: vec![String::new(); rows as usize],
            styles: vec![Vec::new(); rows as usize],
            cursor: Cursor { row: 0, col: 0 },
        }
    }

    /// Applies a delta to the current snapshot to produce a new one.
    pub fn apply(&self, delta: &Delta) -> Result<Snapshot, ApplyError> {
        let mut next = self.clone();
        next.apply_in_place(delta)?;
        Ok(next)
    }

    /// Applies a delta to this snapshot, which stays as it was when the delta is refused.
    pub fn apply_in_place(&mut self, delta: &Delta) -> Result<(), ApplyError> {
        if delta.session != self.session {
            return Err(ApplyError::WrongSession);
        }
        if delta.generation != self.generation {
            return Err(ApplyError::WrongGeneration);
        }
        let expected = self.seq.wrapping_add(1);
        if delta.seq != expected {
            return Err(ApplyError::OutOfOrder {
                expected,
                got: delta.seq,
            });
        }

        for (idx, _) in &delta.rows {
            if *idx >= self.rows {
                return Err(ApplyError::RowOutOfRange(*idx));
            }
        }

        if delta.cursor.row >= self.rows || delta.cursor.col > self.cols {
            return Err(ApplyError::CursorOutOfRange);
        }

        self.lines.resize(usize::from(self.rows), String::new());
        self.styles.resize(usize::from(self.rows), Vec::new());
        for (i, (idx, content)) in delta.rows.iter().enumerate() {
            if let Some(line) = self.lines.get_mut(usize::from(*idx)) {
                line.clone_from(content);
            }
            if let Some(runs) = self.styles.get_mut(usize::from(*idx)) {
                match delta.styles.get(i) {
                    Some(new) => runs.clone_from(new),
                    None => runs.clear(),
                }
            }
        }
        self.seq = delta.seq;
        self.cursor = delta.cursor;
        Ok(())
    }
}
