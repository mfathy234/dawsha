//! Finds the lines each edit wrote by looking for the edit's new text in the file as it is now.

use crate::edit_change::{EditChange, EditPiece};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

const MAX_OCCURRENCES: usize = 50;
const ALIGN_WINDOW: usize = 400;

/// An edit to place in a file: when it happened and the text it wrote, if the transcript kept it.
#[derive(Debug, Clone, PartialEq)]
pub struct LocatableEdit {
    pub at: i64,
    pub change: Option<EditChange>,
}

/// Where the edits landed in a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Located {
    /// Line (1-based, as the editor numbers them) to the index of the edit that wrote it.
    pub owners: BTreeMap<usize, usize>,
    /// Edits whose lines could not be told apart from the file, so the caller has to estimate them.
    pub estimate: BTreeSet<usize>,
    /// How many lines each edit was placed on.
    pub placed: BTreeMap<usize, usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placement {
    Placed,
    Gone,
    Unsure,
}

fn normal(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn occurrences(haystack: &str, needle: &str) -> Vec<usize> {
    let mut found = Vec::new();
    if needle.is_empty() {
        return found;
    }
    let mut from = 0;
    while found.len() < MAX_OCCURRENCES {
        let Some(at) = haystack.get(from..).and_then(|rest| rest.find(needle)) else {
            break;
        };
        found.push(from + at);
        from += at + needle.len();
    }
    found
}

/// Line starts of a text, so byte offsets can be turned into 1-based line numbers.
struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        let starts = std::iter::once(0)
            .chain(
                text.bytes()
                    .enumerate()
                    .filter(|(_, byte)| *byte == b'\n')
                    .map(|(at, _)| at + 1),
            )
            .collect();
        Self { text, starts }
    }

    fn line_at(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset)
    }

    /// The first and last line of a block, ignoring line breaks around it; None when the block is only line breaks.
    fn span(&self, offset: usize, length: usize) -> Option<(usize, usize)> {
        if length == 0 {
            return None;
        }
        let bytes = self.text.as_bytes();
        let mut start = offset;
        let mut end = offset + length - 1;
        while start <= end && bytes.get(start) == Some(&b'\n') {
            start += 1;
        }
        while end > start && bytes.get(end) == Some(&b'\n') {
            end -= 1;
        }
        (start <= end).then(|| (self.line_at(start), self.line_at(end)))
    }
}

struct Placer<'a> {
    lines: Lines<'a>,
    file_lines: Vec<&'a str>,
    located: Located,
}

impl Placer<'_> {
    fn claim(&mut self, index: usize, from: usize, to: usize) {
        for line in from..=to {
            if let Entry::Vacant(slot) = self.located.owners.entry(line) {
                slot.insert(index);
                *self.located.placed.entry(index).or_insert(0) += 1;
            }
        }
    }

    fn is_free(&self, (from, to): (usize, usize)) -> bool {
        (from..=to).any(|line| !self.located.owners.contains_key(&line))
    }

    fn place(&mut self, index: usize, piece: &EditPiece) -> Placement {
        let body = normal(&piece.text);
        if body.trim().is_empty() {
            return Placement::Placed;
        }
        if piece.before.is_some() || piece.after.is_some() {
            let before = piece
                .before
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|s| format!("{}\n", normal(s)))
                .unwrap_or_default();
            let after = piece
                .after
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|s| format!("\n{}", normal(s)))
                .unwrap_or_default();
            let anchored = occurrences(self.lines.text, &format!("{before}{body}{after}"));
            if let [only] = anchored.as_slice() {
                if let Some((from, to)) = self.lines.span(only + before.len(), body.len()) {
                    self.claim(index, from, to);
                }
                return Placement::Placed;
            }
        }
        let spots: Vec<(usize, usize)> = occurrences(self.lines.text, &body)
            .into_iter()
            .filter_map(|at| self.lines.span(at, body.len()))
            .collect();
        let open: Vec<(usize, usize)> = spots
            .iter()
            .copied()
            .filter(|spot| self.is_free(*spot))
            .collect();
        if piece.all && !spots.is_empty() {
            for (from, to) in spots {
                self.claim(index, from, to);
            }
            return Placement::Placed;
        }
        match (open.as_slice(), spots.is_empty()) {
            ([(from, to)], _) => {
                self.claim(index, *from, *to);
                Placement::Placed
            }
            ([_, _, ..], _) => Placement::Unsure,
            (_, false) => Placement::Placed,
            _ => Placement::Gone,
        }
    }

    /// Places the lines of a written file in order, skipping lines a person changed afterwards.
    fn align(&mut self, index: usize, piece: &EditPiece) {
        let mut pointer = 0;
        for line in normal(&piece.text).split('\n') {
            if line.trim().is_empty() {
                continue;
            }
            let stop = self.file_lines.len().min(pointer + ALIGN_WINDOW);
            if let Some(at) = (pointer..stop).find(|at| self.file_lines[*at] == line) {
                self.claim(index, at + 1, at + 1);
                pointer = at + 1;
            }
        }
    }
}

/// Finds the lines each edit wrote. Newest edits are placed first, so text a later edit rewrote is not given to an earlier one.
/// An edit whose text is gone was overwritten and gets no lines; one with no text, or whose text matches in several places,
/// is left to the caller's estimate.
pub fn locate_edits(file_text: &str, edits: &[LocatableEdit]) -> Located {
    let text = normal(file_text);
    let file_lines: Vec<&str> = text.split('\n').collect();
    let deleted_at = edits
        .iter()
        .filter(|edit| edit.change.as_ref().is_some_and(|change| change.deleted))
        .map(|edit| edit.at)
        .max();
    let mut order: Vec<usize> = (0..edits.len()).collect();
    order.sort_by(|a, b| edits[*b].at.cmp(&edits[*a].at).then(b.cmp(a)));
    let mut placer = Placer {
        lines: Lines::new(&text),
        file_lines,
        located: Located::default(),
    };
    for index in order {
        let edit = &edits[index];
        let Some(change) = &edit.change else {
            placer.located.estimate.insert(index);
            continue;
        };
        if change.deleted || deleted_at.is_some_and(|latest| edit.at < latest) {
            continue;
        }
        let mut unsure = false;
        for piece in &change.pieces {
            match placer.place(index, piece) {
                Placement::Unsure => unsure = true,
                Placement::Gone if change.whole => placer.align(index, piece),
                _ => {}
            }
        }
        if unsure {
            placer.located.estimate.insert(index);
        }
    }
    placer.located
}
