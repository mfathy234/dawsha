//! Which files go with a deleted note, and when an edit must take a new id. Only files named by the
//! deleted note are looked at; the folder is never swept.

use super::block;
use super::store::{self, Fault};
use crate::home_todos::HomeTodo;
use std::path::Path;

/// A drawing a deleted note named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone {
    pub id: String,
    pub note: String,
    /// An agent wrote the note, so only what was made in it is its own.
    pub agent: bool,
}

/// The drawings named by the items of `before` that `after` no longer has.
pub fn gone(before: &[HomeTodo], after: &[HomeTodo]) -> Vec<Gone> {
    before
        .iter()
        .filter(|item| !after.iter().any(|kept| kept.id == item.id))
        .flat_map(|item| {
            block::find(&item.body).into_iter().map(move |found| Gone {
                id: found.block.id,
                note: item.id.clone(),
                agent: item.author.is_some(),
            })
        })
        .collect()
}

/// Whether any item but `note` mentions the id anywhere in its words.
pub fn held_elsewhere(items: &[HomeTodo], note: &str, id: &str) -> bool {
    items
        .iter()
        .any(|item| item.id != note && item.body.contains(id))
}

/// Removes what is nobody's any more. `left` is the list as it was saved.
pub fn release(folder: &Path, gone: &[Gone], left: &[HomeTodo]) -> Result<(), String> {
    let mut failed = None;
    for drawing in gone {
        if held_elsewhere(left, &drawing.note, &drawing.id) {
            continue;
        }
        let owner = match store::load(folder, &drawing.id) {
            Ok(saved) => saved.note,
            Err(_) => continue,
        };
        let orphaned = !drawing.agent && !left.iter().any(|item| item.id == owner);
        if owner != drawing.note && !orphaned {
            continue;
        }
        match store::remove(folder, &drawing.id) {
            Ok(()) | Err(Fault::Missing) => {}
            Err(fault) => failed = Some(fault.to_string()),
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Whether the note may show and open a drawing made in `owner`. An agent's note only shows its own.
pub fn may_open(item: &HomeTodo, owner: &str) -> bool {
    item.author.is_none() || item.id == owner
}

/// Whether saving from `note` must take a new id, so no other note's picture changes.
pub fn must_copy(items: &[HomeTodo], note: &str, id: &str, owner: &str) -> bool {
    owner != note || held_elsewhere(items, note, id)
}
