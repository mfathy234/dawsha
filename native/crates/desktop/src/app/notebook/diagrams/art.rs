//! The pictures of the diagrams on screen, kept by colours and text.

use crate::diagram_draw::{Colors, Fault, Picture};
use std::collections::{HashMap, VecDeque};

/// The most pictures kept besides the ones on screen.
const KEPT: usize = 64;

/// None while it is being drawn.
type Shot = Option<Result<Picture, Fault>>;

#[derive(Debug, Default)]
pub struct Art {
    shots: HashMap<(Colors, String), Shot>,
    order: VecDeque<(Colors, String)>,
}

impl Art {
    pub fn get(&self, colors: Colors, source: &str) -> Option<&Result<Picture, Fault>> {
        self.shots.get(&(colors, source.to_string()))?.as_ref()
    }

    /// Whether this one still has to be drawn; it counts as being drawn from now on.
    pub(super) fn want(&mut self, colors: Colors, source: &str) -> bool {
        let key = (colors, source.to_string());
        if self.shots.contains_key(&key) {
            return false;
        }
        self.order.push_back(key.clone());
        self.shots.insert(key, None);
        true
    }

    pub(super) fn put(&mut self, colors: Colors, source: String, drawn: Result<Picture, Fault>) {
        if let Some(shot) = self.shots.get_mut(&(colors, source)) {
            *shot = Some(drawn);
        }
    }

    /// Forgets the oldest ones that are not on screen.
    pub(super) fn prune(&mut self, colors: Colors, wanted: &[String]) {
        let mut over = self.order.len().saturating_sub(KEPT);
        if over == 0 {
            return;
        }
        let shots = &mut self.shots;
        self.order.retain(|key| {
            let drop = over > 0 && !(key.0 == colors && wanted.contains(&key.1));
            if drop {
                over -= 1;
                shots.remove(key);
            }
            !drop
        });
    }
}
