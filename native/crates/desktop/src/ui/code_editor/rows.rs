//! Which text stands on which row of the screen, with wrapped and folded lines, and how far to scroll to see the caret.

/// The new scroll offset that shows `at..at + len` with `margin` of room around it. A target far off the view is centred.
pub fn follow(offset: f32, view: f32, at: f32, len: f32, margin: f32, max: f32) -> f32 {
    let margin = margin.min(((view - len) / 2.0).max(0.0));
    let far = at + len < offset - view || at > offset + view * 2.0;
    let next = if far {
        at - (view - len) / 2.0
    } else if at - margin < offset {
        at - margin
    } else if at + len + margin > offset + view {
        at + len + margin - view
    } else {
        offset
    };
    next.clamp(0.0, max.max(0.0))
}

/// A line's text with tabs spread to their stops, and where each character boundary went.
pub(super) fn expand(line: &str, tab: usize) -> (String, Vec<usize>) {
    let tab = tab.max(1);
    let mut shown = String::with_capacity(line.len());
    let mut map = vec![0];
    let mut column = 0;
    for ch in line.chars() {
        if ch == '\t' {
            let width = tab - column % tab;
            shown.extend(std::iter::repeat_n(' ', width));
            column += width;
        } else {
            shown.push(ch);
            column += 1;
        }
        map.push(column);
    }
    (shown, map)
}

/// The character columns a line's rows start at when at most `cols` characters fit on one.
pub(super) fn wrap_starts(line: &str, tab: usize, cols: usize) -> Vec<usize> {
    let cols = cols.max(8);
    let (_, map) = expand(line, tab);
    let chars: Vec<char> = line.chars().collect();
    let at = |index: usize| map.get(index).copied().unwrap_or_default();
    let mut starts = vec![0];
    let mut start = 0;
    let mut space = None;
    for index in 0..chars.len() {
        if at(index + 1) - at(start) > cols && index > start {
            start = space.filter(|&after| after > start).unwrap_or(index);
            starts.push(start);
        }
        if chars.get(index).is_some_and(|ch| ch.is_whitespace()) {
            space = Some(index + 1);
        }
    }
    starts
}

/// The rows each line takes (none when folded away) and the row each line starts on.
#[derive(Debug, Default)]
pub struct RowMap {
    starts: Vec<u32>,
    /// One row a line, so no list is needed.
    plain: Option<usize>,
}

impl RowMap {
    /// Lays out lines that take `counts` rows each.
    pub fn new(counts: impl Iterator<Item = u32>) -> Self {
        let mut total = 0;
        let mut starts = vec![0];
        starts.extend(counts.map(|count| {
            total += count;
            total
        }));
        Self {
            starts,
            plain: None,
        }
    }

    /// `lines` lines of one row each.
    pub fn plain(lines: usize) -> Self {
        Self {
            starts: Vec::new(),
            plain: Some(lines),
        }
    }

    /// The number of rows.
    pub fn total(&self) -> usize {
        if let Some(lines) = self.plain {
            return lines;
        }
        self.starts.last().copied().unwrap_or(0) as usize
    }

    /// The first row of a line.
    pub fn row_of(&self, line: usize) -> usize {
        if let Some(lines) = self.plain {
            return line.min(lines);
        }
        self.starts
            .get(line)
            .or(self.starts.last())
            .copied()
            .unwrap_or(0) as usize
    }

    /// True when a line is on no row.
    pub fn hidden(&self, line: usize) -> bool {
        if let Some(lines) = self.plain {
            return line >= lines;
        }
        self.starts.get(line) == self.starts.get(line + 1)
    }

    /// The line on a row, and which of the line's rows it is.
    pub fn line_at(&self, row: usize) -> (usize, usize) {
        let row = row.min(self.total().saturating_sub(1));
        if self.plain.is_some() {
            return (row, 0);
        }
        let line = self
            .starts
            .partition_point(|&start| start as usize <= row)
            .saturating_sub(1);
        (line, row - self.row_of(line))
    }
}
