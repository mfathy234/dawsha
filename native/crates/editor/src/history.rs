//! Undo and redo in groups. Typing with the cursor moving on coalesces into one group until a pause or a cursor jump; any other command is a group of its own.

use crate::buffer::Change;
use crate::selection::Selections;

/// What a command was, for grouping: only plain typing coalesces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    Other,
}

/// One applied edit: its changes in the coordinates before it, and the text each change removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub changes: Vec<Change>,
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    kind: EditKind,
    open: bool,
    transactions: Vec<Transaction>,
    before: Selections,
    after: Selections,
}

/// The undo and redo stacks, and the state the file was last saved in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    undo: Vec<Group>,
    redo: Vec<Group>,
    saved: Option<usize>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            saved: Some(0),
        }
    }
}

/// What an undo or redo step must do: each batch is applied to the buffer in turn, then the selections are set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub batches: Vec<Vec<Change>>,
    pub selections: Selections,
}

impl History {
    /// Records an applied edit. It joins the open group when both are typing and the cursors have not moved since.
    pub fn record(
        &mut self,
        transaction: Transaction,
        kind: EditKind,
        before: &Selections,
        after: &Selections,
    ) {
        let depth = self.undo.len();
        let joins = self.undo.last().is_some_and(|top| {
            top.open
                && kind == EditKind::Typing
                && top.kind == EditKind::Typing
                && top.after == *before
        });
        if joins {
            if let Some(top) = self.undo.last_mut() {
                top.transactions.push(transaction);
                top.after = after.clone();
            }
            if self.saved == Some(depth) {
                self.saved = None;
            }
        } else {
            if self.saved.is_some_and(|saved| saved > depth) {
                self.saved = None;
            }
            self.undo.push(Group {
                kind,
                open: kind == EditKind::Typing,
                transactions: vec![transaction],
                before: before.clone(),
                after: after.clone(),
            });
        }
        self.redo.clear();
    }

    /// Closes the open group, so the next typing starts a new one. The editor calls this after a pause.
    pub fn break_group(&mut self) {
        if let Some(top) = self.undo.last_mut() {
            top.open = false;
        }
    }

    /// Takes back the newest group, or None when there is nothing to undo.
    pub fn undo(&mut self) -> Option<Step> {
        let group = self.undo.pop()?;
        let batches = group.transactions.iter().rev().map(invert).collect();
        let selections = group.before.clone();
        self.redo.push(group);
        Some(Step {
            batches,
            selections,
        })
    }

    /// Replays the newest undone group, or None when there is nothing to redo.
    pub fn redo(&mut self) -> Option<Step> {
        let group = self.redo.pop()?;
        let batches = group
            .transactions
            .iter()
            .map(|transaction| transaction.changes.clone())
            .collect();
        let selections = group.after.clone();
        self.undo.push(Group {
            open: false,
            ..group
        });
        Some(Step {
            batches,
            selections,
        })
    }

    /// Marks the current state as the one on disk.
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.undo.len());
    }

    /// Forgets the saved state, when what is on disk matches no point of the history.
    pub fn mark_unsaved(&mut self) {
        self.saved = None;
    }

    /// True when the text differs from the last saved state, including after an undo past it.
    pub fn is_dirty(&self) -> bool {
        self.saved != Some(self.undo.len())
    }

    /// True when an undo group is available.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// True when an undone group can be replayed.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// The changes that put back what a transaction replaced. They are in the coordinates after the transaction, so they apply to the buffer as it is now.
fn invert(transaction: &Transaction) -> Vec<Change> {
    let (mut added, mut removed) = (0usize, 0usize);
    transaction
        .changes
        .iter()
        .zip(&transaction.removed)
        .map(|(change, removed_text)| {
            let inserted = change.text.chars().count();
            let start = change.start + added - removed;
            added += inserted;
            removed += change.end - change.start;
            Change {
                start,
                end: start + inserted,
                text: removed_text.clone(),
            }
        })
        .collect()
}
