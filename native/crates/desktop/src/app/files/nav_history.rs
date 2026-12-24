//! Bounded back and forward history for jumps between Files editor positions.

const MAX_ENTRIES: usize = 100;

/// A project-relative editor position that can be revisited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point {
    /// Project-relative file path.
    pub path: String,
    /// Unicode character offset in the editor buffer.
    pub offset: usize,
}

impl Point {
    /// Creates a history point for one path and character offset.
    pub fn new(path: impl Into<String>, offset: usize) -> Self {
        Self {
            path: path.into(),
            offset,
        }
    }
}

/// Back and forward destinations for code navigation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    back: Vec<Point>,
    forward: Vec<Point>,
}

impl History {
    /// Records the current location before a navigation jump and clears Forward history.
    pub fn record(&mut self, point: Point) {
        if self.back.last() != Some(&point) {
            self.back.push(point);
            if self.back.len() > MAX_ENTRIES {
                self.back.remove(0);
            }
        }
        self.forward.clear();
    }

    /// Moves one step back and records the current location for Forward.
    pub fn back(&mut self, current: Point) -> Option<Point> {
        let target = self.back.pop()?;
        Self::push_bounded(&mut self.forward, current);
        Some(target)
    }

    /// Moves one step forward and records the current location for Back.
    pub fn forward(&mut self, current: Point) -> Option<Point> {
        let target = self.forward.pop()?;
        Self::push_bounded(&mut self.back, current);
        Some(target)
    }

    /// Removes positions for a file whose tab closed.
    pub fn forget(&mut self, path: &str) {
        self.back.retain(|point| point.path != path);
        self.forward.retain(|point| point.path != path);
    }

    /// Number of available Back destinations.
    pub fn back_len(&self) -> usize {
        self.back.len()
    }

    /// Number of available Forward destinations.
    pub fn forward_len(&self) -> usize {
        self.forward.len()
    }

    fn push_bounded(values: &mut Vec<Point>, point: Point) {
        if values.last() != Some(&point) {
            values.push(point);
            if values.len() > MAX_ENTRIES {
                values.remove(0);
            }
        }
    }
}
