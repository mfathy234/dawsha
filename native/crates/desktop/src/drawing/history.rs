//! The items of a sheet through time. Unchanged items are shared, so a step back costs little.

use super::model::{Item, ITEMS_MAX, POINTS_MAX, UNDO_MAX};
use std::sync::Arc;

pub type Items = Vec<Arc<Item>>;

/// The cap an addition ran into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Full {
    Items,
    Points,
}

impl Full {
    pub fn words(self) -> &'static str {
        match self {
            Full::Items => "This drawing is full: it holds 5,000 things.",
            Full::Points => "This drawing is full: no more pen lines fit.",
        }
    }
}

pub fn points(items: &Items) -> usize {
    items.iter().map(|item| item.mark().points()).sum()
}

pub fn added(items: &Items, item: Item) -> Result<Items, Full> {
    if items.len() >= ITEMS_MAX {
        return Err(Full::Items);
    }
    let new = item.mark().points();
    if new > 0 && points(items) + new > POINTS_MAX {
        return Err(Full::Points);
    }
    let mut next = items.clone();
    next.push(Arc::new(item));
    Ok(next)
}

/// The items without those at `gone`.
pub fn without(items: &Items, gone: &[usize]) -> Items {
    items
        .iter()
        .enumerate()
        .filter(|(at, _)| !gone.contains(at))
        .map(|(_, item)| item.clone())
        .collect()
}

pub fn moved(items: &Items, at: usize, dx: f32, dy: f32) -> Items {
    items
        .iter()
        .enumerate()
        .map(|(i, item)| match i == at {
            true => Arc::new(item.moved(dx, dy)),
            false => item.clone(),
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct History {
    now: Arc<Items>,
    undo: Vec<Arc<Items>>,
    redo: Vec<Arc<Items>>,
}

impl History {
    pub fn new(items: Items) -> Self {
        Self {
            now: Arc::new(items),
            ..Self::default()
        }
    }

    pub fn now(&self) -> &Arc<Items> {
        &self.now
    }

    /// `next` as a new step.
    pub fn commit(&self, next: Items) -> Self {
        let mut undo = self.undo.clone();
        undo.push(self.now.clone());
        if undo.len() > UNDO_MAX {
            undo.remove(0);
        }
        Self {
            now: Arc::new(next),
            undo,
            redo: Vec::new(),
        }
    }

    /// `next` in place of the current step, for a gesture that is still going.
    pub fn amend(&self, next: Items) -> Self {
        Self {
            now: Arc::new(next),
            ..self.clone()
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undone(&self) -> Self {
        let mut next = self.clone();
        if let Some(past) = next.undo.pop() {
            next.redo.push(std::mem::replace(&mut next.now, past));
        }
        next
    }

    pub fn redone(&self) -> Self {
        let mut next = self.clone();
        if let Some(future) = next.redo.pop() {
            next.undo.push(std::mem::replace(&mut next.now, future));
        }
        next
    }
}
