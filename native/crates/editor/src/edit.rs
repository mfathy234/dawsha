//! One command's result: the changes to the buffer and where the cursors end up. Offsets map through changes the way a caret follows text.

use crate::buffer::Change;
use crate::selection::{Selection, Selections};

/// The changes a command makes, in the coordinates of the buffer before it, and the selections after them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub changes: Vec<Change>,
    pub selections: Selections,
}

impl Edit {
    /// An edit whose selections follow their text through the changes.
    pub fn following(selections: &Selections, mut changes: Vec<Change>) -> Self {
        changes.sort_by_key(|change| (change.start, change.end));
        let mapped = selections.map(|selection| Selection {
            anchor: map_offset(selection.anchor, &changes),
            head: map_offset(selection.head, &changes),
        });
        Self {
            changes,
            selections: mapped,
        }
    }

    /// An edit that leaves the selections as the command set them.
    pub fn with_selections(changes: Vec<Change>, selections: Selections) -> Self {
        Self {
            changes,
            selections,
        }
    }

    /// True when no changes are listed.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }
}

/// Where an offset lands after changes that are sorted by start and do not overlap. An offset at the end of a change moves past it.
pub fn map_offset(offset: usize, changes: &[Change]) -> usize {
    let (mut added, mut removed) = (0usize, 0usize);
    for change in changes {
        if change.end <= offset {
            added += change.text.chars().count();
            removed += change.end - change.start;
        } else if change.start < offset {
            return change.start + added - removed;
        } else {
            break;
        }
    }
    offset + added - removed
}
