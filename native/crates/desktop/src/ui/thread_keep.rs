//! What a thread that builds only the rows near the screen keeps between frames: how tall each row was when it was
//! last built, and where the rows stood when the thread was last drawn. A row that is not built takes its remembered
//! height, or a guess; when the guess is corrected above the screen, the list is scrolled by as much, so what is on
//! screen stays where it is.

use iced::advanced::widget::operation::scrollable::AbsoluteOffset;
use iced::advanced::widget::operation::Scrollable;
use iced::advanced::widget::{Id, Operation};
use iced::{Rectangle, Vector};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The least and the most that is built past each edge of the screen.
const OVER_MIN: f32 = 400.0;
const OVER_MAX: f32 = 1000.0;
/// The share of the screen's height that is built past each of its edges.
const OVER_SHARE: f32 = 0.75;
/// A move smaller than this is not worth a scroll.
const STILL: f32 = 0.5;

pub fn key(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// One row of the thread, built or not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    /// Which row it is, for as long as it is in the thread.
    pub id: u64,
    /// What decides its height: its words and what is open in it.
    pub mark: u64,
    /// Its height until it has been measured.
    pub guess: f32,
    /// The room between it and the row before.
    pub gap: f32,
}

/// Where a row stood in one layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Stood {
    pub id: u64,
    pub top: f32,
    pub height: f32,
    pub built: bool,
}

#[derive(Debug, Default)]
struct Inner {
    /// The width and type the heights were measured at.
    look: u64,
    heights: HashMap<u64, (u64, f32)>,
    /// The guesses that took reading a row's words, by the same keys.
    guesses: HashMap<u64, (u64, f32)>,
    /// The rows as they were last drawn, and as the newest layout placed them.
    drawn: Vec<Stood>,
    now: Vec<Stood>,
    moved: bool,
    /// How far the list was scrolled when it was last drawn, and the furthest it could be.
    offset: f32,
    max: f32,
}

#[derive(Debug, Default, Clone)]
pub struct Kept(Arc<Mutex<Inner>>);

/// The part of the list on screen.
#[derive(Debug, Clone, Copy)]
pub struct Sight {
    pub top: f32,
    pub height: f32,
    /// The list follows its end, so the last rows are built wherever `top` was last seen.
    pub end: bool,
}

impl Kept {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Forgets the heights when the width or the type they were measured at changes.
    pub fn look(&self, look: u64) {
        let mut inner = self.lock();
        if inner.look != look {
            inner.look = look;
            inner.heights.clear();
            inner.guesses.clear();
        }
    }

    /// A row's guessed height, worked out once for each state of the row.
    pub fn guess(&self, id: u64, mark: u64, work: impl FnOnce() -> f32) -> f32 {
        let mut inner = self.lock();
        match inner.guesses.get(&id) {
            Some((held, guess)) if *held == mark => *guess,
            _ => {
                let guess = work();
                inner.guesses.insert(id, (mark, guess));
                guess
            }
        }
    }

    /// Each row's height: as last measured with the same words and folds, else its guess.
    pub fn heights(&self, slots: &[Slot]) -> Vec<f32> {
        let inner = self.lock();
        let known = |slot: &Slot| {
            let (mark, height) = inner.heights.get(&slot.id)?;
            (*mark == slot.mark).then_some(*height)
        };
        slots
            .iter()
            .map(|slot| known(slot).unwrap_or(slot.guess))
            .collect()
    }

    /// Takes one layout: the measured heights of the built rows, and where every row now stands.
    pub(super) fn placed(&self, slots: &[Slot], stood: Vec<Stood>) {
        let mut inner = self.lock();
        for (slot, row) in slots.iter().zip(&stood).filter(|(_, row)| row.built) {
            inner.heights.insert(slot.id, (slot.mark, row.height));
        }
        if inner.heights.len() > slots.len() * 2 + 64 {
            let live: std::collections::HashSet<u64> = slots.iter().map(|slot| slot.id).collect();
            inner.heights.retain(|id, _| live.contains(id));
            inner.guesses.retain(|id, _| live.contains(id));
        }
        if inner.now != stood {
            inner.now = stood;
            inner.moved = true;
        }
    }

    /// The operation that, before a draw, scrolls the list `list` by what was corrected above the screen.
    pub fn settle(&self, list: Id) -> Settle {
        Settle {
            kept: self.clone(),
            list,
        }
    }
}

impl Inner {
    /// How much taller the rows that start above `offset` became without being on screen: rows whose height was a
    /// guess or a memory in one of the two layouts. A built row that grew is a real change, and moves what is under
    /// it as it always did.
    fn corrected(&self, offset: f32) -> f32 {
        let before: HashMap<u64, &Stood> = self.drawn.iter().map(|row| (row.id, row)).collect();
        self.now
            .iter()
            .filter_map(|row| {
                let old = before.get(&row.id)?;
                let unseen = !(row.built && old.built) && old.top < offset;
                unseen.then_some(row.height - old.height)
            })
            .sum()
    }
}

pub struct Settle {
    kept: Kept,
    list: Id,
}

impl<T> Operation<T> for Settle {
    /// The list is the first thing met; nothing under it is looked at.
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation<T>)) {}

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id != Some(&self.list) {
            return;
        }
        let mut inner = self.kept.lock();
        let max = (content.height - bounds.height).max(0.0);
        let mut at = translation.y;
        if std::mem::take(&mut inner.moved) {
            // At the end the list either follows it, which needs nothing, or was cut short by rows that shrank.
            let cut = max < inner.max - STILL && inner.offset < inner.max - 1.0;
            let was = if at < max - STILL {
                Some(at)
            } else {
                cut.then_some(inner.offset)
            };
            if let Some(was) = was {
                let wanted = (was + inner.corrected(was)).clamp(0.0, max);
                if (wanted - at).abs() > STILL {
                    let by = AbsoluteOffset {
                        x: 0.0,
                        y: wanted - at,
                    };
                    state.scroll_by(by, bounds, content);
                    at = wanted;
                }
            }
            inner.drawn = inner.now.clone();
        }
        inner.offset = at;
        inner.max = max;
    }
}

/// Which rows are near the screen, given every row's height, the room between them and above the first.
pub fn in_sight(slots: &[Slot], heights: &[f32], lead: f32, sight: &Sight) -> Vec<bool> {
    let mut tops = Vec::with_capacity(slots.len());
    let mut y = lead;
    for (slot, height) in slots.iter().zip(heights) {
        y += slot.gap;
        tops.push(y);
        y += height;
    }
    let over = (sight.height * OVER_SHARE).clamp(OVER_MIN, OVER_MAX);
    let top = sight.top.clamp(0.0, (y - sight.height).max(0.0));
    let near = (top - over, top + sight.height + over);
    let last = (y - sight.height - over, f32::INFINITY);
    let within = |from: f32, to: f32, (start, end): (f32, f32)| to >= start && from <= end;
    tops.iter()
        .zip(heights)
        .map(|(from, height)| {
            let to = from + height;
            within(*from, to, near) || sight.end && within(*from, to, last)
        })
        .collect()
}
