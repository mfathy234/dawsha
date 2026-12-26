//! Which files go with a deleted note, and when an edit must take a new id. Only files named by the
//! deleted note are looked at; the folder is never swept.

use super::block;
use super::model::Item;
use super::store::{self, Fault};
use super::svg::{self, Colors};
use crate::home_todos::HomeTodo;
use std::path::Path;
use std::sync::Arc;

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

/// The drawings whose block the typing took out of a note's words.
pub fn dropped(before: &str, after: &str, note: &str, agent: bool) -> Vec<Gone> {
    block::find(before)
        .into_iter()
        .filter(|found| !after.contains(&found.block.id))
        .map(|found| Gone {
            id: found.block.id,
            note: note.to_string(),
            agent,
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
        if left.iter().any(|item| item.body.contains(&drawing.id)) {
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

/// The document of a drawing, for a note that may show it. `only` is the note's id when an agent wrote it.
pub fn document(
    folder: &Path,
    id: &str,
    only: Option<&str>,
    colors: &Colors,
) -> Result<String, Fault> {
    let saved = store::load(folder, id)?;
    if only.is_some_and(|note| note != saved.note) {
        return Err(Fault::NotOwned);
    }
    let items = saved
        .items
        .into_iter()
        .map(|mark| Arc::new(Item::new(mark)))
        .collect();
    Ok(svg::document(&items, colors))
}
