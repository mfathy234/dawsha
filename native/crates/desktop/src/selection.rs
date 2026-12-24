//! Module providing mouse text selection functionality over terminal rows.

/// A point in the terminal grid representing a specific character position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub row: usize,
    pub col: usize,
}

/// Represents a text selection defined by an anchor and a head point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    anchor: Point,
    head: Point,
}

impl Selection {
    /// Creates a new selection where the anchor and head are at the same position.
    pub fn new(at: Point) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    /// Returns a copy of the selection with the head point updated to the provided point.
    pub fn extended(self, to: Point) -> Self {
        Self {
            anchor: self.anchor,
            head: to,
        }
    }

    /// Returns true if the anchor and head points are identical (empty selection).
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Returns the start and end points of the selection such that start <= end.
    pub fn ordered(&self) -> (Point, Point) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// Returns true if the given point is within the selection's boundaries.
    pub fn contains(&self, p: Point) -> bool {
        if self.is_empty() {
            return false;
        }

        let (start, end) = self.ordered();

        // Rows strictly between start and end are fully selected.
        if p.row > start.row && p.row < end.row {
            return true;
        }

        if start.row == end.row {
            // On the same row, check if column is within inclusive range.
            return p.row == start.row && p.col >= start.col && p.col <= end.col;
        }

        if p.row == start.row {
            // On the start row, only columns from start.col onwards are selected.
            return p.col >= start.col;
        }

        if p.row == end.row {
            // On the end row, only columns up to end.col are selected.
            return p.col <= end.col;
        }

        false
    }

    /// Returns the text covered by the selection: rows joined by newlines, each without its
    /// trailing spaces, columns clamped to the line.
    pub fn text(&self, lines: &[String]) -> String {
        if self.is_empty() {
            return String::new();
        }
        let (start, end) = self.ordered();
        let rows = lines
            .iter()
            .enumerate()
            .skip(start.row)
            .take(end.row - start.row + 1);
        let pieces: Vec<String> = rows
            .map(|(row, line)| {
                let first = if row == start.row { start.col } else { 0 };
                let last = if row == end.row { end.col } else { usize::MAX };
                let piece: String = crate::arabic_rows::glyphs(line)
                    .into_iter()
                    .enumerate()
                    .filter(|(c, _)| (first..=last).contains(c))
                    .map(|(_, glyph)| glyph)
                    .collect();
                piece.trim_end_matches(' ').to_string()
            })
            .collect();
        pieces.join("\n")
    }
}

/// Returns the inclusive (start, end) character columns of a word run containing the char at `col`.
/// A word character is defined as alphanumeric or an underscore.
pub fn word_at(line: &str, col: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = line.chars().collect();
    if col >= chars.len() {
        return None;
    }

    let c = chars[col];
    if c.is_alphanumeric() || c == '_' {
        let mut start = col;
        while start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
            start -= 1;
        }

        let mut end = col;
        while end + 1 < chars.len() && (chars[end + 1].is_alphanumeric() || chars[end + 1] == '_') {
            end += 1;
        }

        Some((start, end))
    } else {
        None
    }
}
