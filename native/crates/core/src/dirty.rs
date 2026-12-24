//! Module for tracking dirty screen rows.

/// One flag per row plus a count, so `is_clean` is constant time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirtyRows {
    rows: usize,
    dirty_map: Vec<bool>,
    dirty_count: usize,
}

impl DirtyRows {
    /// Creates a new `DirtyRows` instance with the specified number of rows.
    pub fn new(rows: usize) -> Self {
        Self {
            rows,
            dirty_map: vec![false; rows],
            dirty_count: 0,
        }
    }

    /// Returns the current number of rows.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Marks a specific row as dirty if it is within bounds.
    pub fn mark(&mut self, row: usize) {
        if row < self.rows && !self.dirty_map[row] {
            self.dirty_map[row] = true;
            self.dirty_count += 1;
        }
    }

    /// Marks a range of rows as dirty, clamped to the current bounds.
    pub fn mark_range(&mut self, start: usize, end: usize) {
        let start_clamped = start.min(self.rows);
        let end_clamped = end.min(self.rows);
        for i in start_clamped..end_clamped {
            if !self.dirty_map[i] {
                self.dirty_map[i] = true;
                self.dirty_count += 1;
            }
        }
    }

    /// Marks all rows as dirty.
    pub fn mark_all(&mut self) {
        for i in 0..self.rows {
            self.dirty_map[i] = true;
        }
        self.dirty_count = self.rows;
    }

    /// Returns true if no rows are dirty.
    pub fn is_clean(&self) -> bool {
        self.dirty_count == 0
    }

    /// Returns a sorted list of unique dirty row indices and clears the state.
    pub fn take(&mut self) -> Vec<usize> {
        let mut result = Vec::new();
        for (i, &is_dirty) in self.dirty_map.iter().enumerate() {
            if is_dirty {
                result.push(i);
            }
        }
        self.dirty_map.fill(false);
        self.dirty_count = 0;
        result
    }

    /// Resizes the row count and marks every row in the new range as dirty.
    pub fn resize(&mut self, rows: usize) {
        self.rows = rows;
        if self.dirty_map.len() < rows {
            self.dirty_map.resize(rows, false);
        } else if self.dirty_map.len() > rows {
            self.dirty_map.truncate(rows);
        }
        for i in 0..self.rows {
            self.dirty_map[i] = true;
        }
        self.dirty_count = self.rows;
    }
}
