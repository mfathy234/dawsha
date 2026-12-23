//! One open file: its buffer, cursors, undo history and the encoding it loads and saves with. The view drives it with key commands.

use crate::buffer::{Buffer, Change, EditError, Position};
use crate::document::{self, Encoding, LineEnding, LoadError};
use crate::edit::{map_offset, Edit};
use crate::find::{self, FindOptions};
use crate::history::{EditKind, History, Transaction};
use crate::motion::{self, Motion};
use crate::selection::{self, Selection, Selections};

/// The text of one file with its cursors and undo history.
#[derive(Debug, Clone)]
pub struct Editor {
    buffer: Buffer,
    selections: Selections,
    history: History,
    encoding: Encoding,
    line_ending: LineEnding,
    line_endings: Vec<LineEnding>,
    mixed_line_endings: bool,
    goal_column: Option<usize>,
    occurrence_search: Option<OccurrenceSearch>,
}

#[derive(Debug, Clone)]
struct OccurrenceSearch {
    query: String,
    case_sensitive: bool,
    whole_word: bool,
}

impl Editor {
    /// Opens the bytes of a file. Binary and invalid text are refused.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, LoadError> {
        let document = document::decode(bytes)?;
        Ok(Self {
            buffer: Buffer::new(&document.text),
            selections: Selections::at(0),
            history: History::default(),
            encoding: document.encoding,
            line_ending: document.line_ending,
            line_endings: document.line_endings,
            mixed_line_endings: document.mixed_line_endings,
            goal_column: None,
            occurrence_search: None,
        })
    }

    /// An editor for text that is UTF-8 with `\n` line endings, as a new file is.
    pub fn from_text(text: &str) -> Self {
        Self {
            buffer: Buffer::new(text),
            selections: Selections::at(0),
            history: History::default(),
            encoding: Encoding::Utf8,
            line_ending: LineEnding::Lf,
            line_endings: Vec::new(),
            mixed_line_endings: false,
            goal_column: None,
            occurrence_search: None,
        }
    }

    /// The bytes a save writes: the text in the file's encoding, with the line ending it had.
    pub fn to_bytes(&self) -> Vec<u8> {
        document::encode_with_endings(
            &self.buffer.text(),
            self.encoding,
            &self.line_endings,
            self.line_ending,
        )
    }

    /// The buffer, for reading lines and offsets.
    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// The whole text with `\n` line breaks.
    pub fn text(&self) -> String {
        self.buffer.text()
    }

    /// The cursors and selections.
    pub fn selections(&self) -> &Selections {
        &self.selections
    }

    /// The encoding the file is saved with.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// The line ending the file is saved with.
    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// True when the file had more than one kind of line ending.
    pub fn mixed_line_endings(&self) -> bool {
        self.mixed_line_endings
    }

    /// Marks the current text as saved, so the dirty flag clears.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// Marks the text as unsaved, when the disk holds something the history never did.
    pub fn mark_unsaved(&mut self) {
        self.history.mark_unsaved();
    }

    /// True when the text differs from the last saved state.
    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty()
    }

    /// Replaces every cursor's selection with typed text. A single character typed without a line break is typing for undo grouping.
    pub fn insert_text(&mut self, text: &str) -> Result<(), EditError> {
        let kind = if text.chars().count() == 1 && !text.contains('\n') {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        let edit = self.collapsing(self.replacements(text));
        self.commit(edit, kind)
    }

    /// Text from an input method: one undo step of its own, however long it is.
    pub fn insert_composed(&mut self, text: &str) -> Result<(), EditError> {
        let edit = self.collapsing(self.replacements(text));
        self.commit(edit, EditKind::Other)
    }

    /// Backspace: deletes each selection, or the grapheme before each caret.
    pub fn delete_backward(&mut self) -> Result<(), EditError> {
        let changes = self.deletions(motion::grapheme_left);
        let edit = self.collapsing(changes);
        self.commit(edit, EditKind::Other)
    }

    /// Delete: deletes each selection, or the grapheme after each caret.
    pub fn delete_forward(&mut self) -> Result<(), EditError> {
        let changes = self.deletions(motion::grapheme_right);
        let edit = self.collapsing(changes);
        self.commit(edit, EditKind::Other)
    }

    /// Runs a command's edit: its changes go to the buffer and its selections replace the current ones.
    pub fn apply(&mut self, edit: Edit) -> Result<(), EditError> {
        self.commit(edit, EditKind::Other)
    }

    /// Moves every cursor. With `extend` the anchors stay and the selections grow; without it a selection collapses.
    pub fn move_cursors(&mut self, motion: Motion, extend: bool) {
        let goal = match motion {
            Motion::Up | Motion::Down => Some(self.goal_column.unwrap_or_else(|| {
                self.buffer
                    .position_of(self.selections.primary().head)
                    .column
            })),
            _ => None,
        };
        self.goal_column = goal;
        let buffer = &self.buffer;
        let next = self.selections.map(|selection| {
            let head = target_offset(buffer, selection, motion, goal, extend);
            let anchor = if extend { selection.anchor } else { head };
            Selection { anchor, head }
        });
        self.selections = next;
    }

    /// Replaces the cursors with the given ones, as a click or a menu command does.
    pub fn set_selections(&mut self, selections: Selections) {
        self.goal_column = None;
        self.selections = selections;
        self.occurrence_search = None;
    }

    /// Selects the word under each caret, or the run of spaces or separators when the caret is on those.
    pub fn select_word(&mut self) {
        let buffer = &self.buffer;
        let next = self
            .selections
            .map(|selection| match motion::word_at(buffer, selection.head) {
                Some(range) => Selection {
                    anchor: range.start,
                    head: range.end,
                },
                None => selection,
            });
        self.selections = next;
    }

    /// Selects the whole line of the primary caret, with its break.
    pub fn select_line(&mut self) {
        let line = selection::line_selection(&self.buffer, self.selections.primary().head);
        self.selections = Selections::single(line);
    }

    /// Selects the whole text.
    pub fn select_all(&mut self) {
        self.selections = Selections::single(Selection {
            anchor: 0,
            head: self.buffer.len_chars(),
        });
    }

    /// Adds the word under the caret, then each next exact whole-word match, wrapping past existing selections.
    pub fn add_selection_to_next_find_match(&mut self) {
        if self.occurrence_search.is_none() {
            let primary = self.selections.primary();
            if primary.is_empty() {
                let Some(range) = motion::word_at(&self.buffer, primary.head) else {
                    return;
                };
                let query = self.buffer.slice(range.start, range.end);
                self.selections = Selections::single(Selection {
                    anchor: range.start,
                    head: range.end,
                });
                self.occurrence_search = Some(OccurrenceSearch {
                    query,
                    case_sensitive: true,
                    whole_word: true,
                });
                return;
            }
            self.occurrence_search = Some(OccurrenceSearch {
                query: self.buffer.slice(primary.start(), primary.end()),
                case_sensitive: true,
                whole_word: false,
            });
        }
        let Some(search) = self.occurrence_search.as_ref() else {
            return;
        };
        let options = FindOptions {
            case_sensitive: search.case_sensitive,
            whole_word: search.whole_word,
            regex: false,
        };
        let Ok(matches) = find::find_all(&self.buffer, &search.query, options) else {
            return;
        };
        if matches.is_empty() {
            return;
        }
        let primary = self.selections.primary();
        let next = matches
            .iter()
            .filter(|range| range.start >= primary.end())
            .chain(matches.iter().filter(|range| range.start < primary.end()))
            .find(|range| !self.selections.items().iter().any(|s| s.range() == **range));
        if let Some(range) = next {
            let mut items = self.selections.items().to_vec();
            items.push(Selection {
                anchor: range.start,
                head: range.end,
            });
            let index = items.len() - 1;
            self.selections = Selections::from_list(items, index);
        }
    }

    /// Selects all exact occurrences of the selected text or word under the caret.
    pub fn select_all_occurrences(&mut self) {
        let primary = self.selections.primary();
        let range = if primary.is_empty() {
            motion::word_at(&self.buffer, primary.head)
        } else {
            Some(primary.range())
        };
        let Some(range) = range else {
            return;
        };
        let query = self.buffer.slice(range.start, range.end);
        let options = FindOptions {
            case_sensitive: true,
            whole_word: primary.is_empty(),
            regex: false,
        };
        let Ok(matches) = find::find_all(&self.buffer, &query, options) else {
            return;
        };
        let items: Vec<Selection> = matches
            .iter()
            .map(|found| Selection {
                anchor: found.start,
                head: found.end,
            })
            .collect();
        if !items.is_empty() {
            self.selections = Selections::from_list(items, 0);
        }
        self.occurrence_search = None;
    }

    /// Adds a caret one line above or below the primary one, at the same column when the line is long enough.
    pub fn add_cursor_vertical(&mut self, delta: isize) {
        let primary = self.selections.primary();
        let position = self.buffer.position_of(primary.head);
        let target = motion::vertical(&self.buffer, primary.head, delta, position.column);
        if self.buffer.position_of(target).line == position.line {
            return;
        }
        let mut items = self.selections.items().to_vec();
        items.push(Selection::cursor(target));
        let index = items.len() - 1;
        self.selections = Selections::from_list(items, index);
    }

    /// A box selection between two positions, one selection per line.
    pub fn column_select(&mut self, anchor: Position, head: Position) {
        self.goal_column = None;
        self.selections = selection::column_selections(&self.buffer, anchor, head);
    }

    /// Ends the open undo group, as a pause in typing does, so the next typing is its own undo step.
    pub fn break_undo_group(&mut self) {
        self.history.break_group();
    }

    /// Takes back the newest undo group. Returns false when there is nothing to undo.
    pub fn undo(&mut self) -> Result<bool, EditError> {
        let Some(step) = self.history.undo() else {
            return Ok(false);
        };
        self.replay(step.batches)?;
        self.selections = step.selections;
        Ok(true)
    }

    /// Replays the newest undone group. Returns false when there is nothing to redo.
    pub fn redo(&mut self) -> Result<bool, EditError> {
        let Some(step) = self.history.redo() else {
            return Ok(false);
        };
        self.replay(step.batches)?;
        self.selections = step.selections;
        Ok(true)
    }

    /// True when an undo group is available.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// True when an undone group can be replayed.
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    fn replay(&mut self, batches: Vec<Vec<Change>>) -> Result<(), EditError> {
        for batch in batches {
            let next_endings =
                update_line_endings(&self.buffer, &self.line_endings, &batch, self.line_ending);
            self.buffer.apply(&batch)?;
            self.line_endings = next_endings;
        }
        Ok(())
    }

    fn replacements(&self, text: &str) -> Vec<Change> {
        self.selections
            .items()
            .iter()
            .map(|selection| Change {
                start: selection.start(),
                end: selection.end(),
                text: text.to_string(),
            })
            .collect()
    }

    fn deletions(&self, step: fn(&Buffer, usize) -> usize) -> Vec<Change> {
        self.selections
            .items()
            .iter()
            .filter_map(|selection| {
                if !selection.is_empty() {
                    return Some(Change {
                        start: selection.start(),
                        end: selection.end(),
                        text: String::new(),
                    });
                }
                let other = step(&self.buffer, selection.head);
                let (start, end) = (other.min(selection.head), other.max(selection.head));
                (start != end).then(|| Change {
                    start,
                    end,
                    text: String::new(),
                })
            })
            .collect()
    }

    /// An edit that leaves one caret after each change, where the selection ended.
    fn collapsing(&self, mut changes: Vec<Change>) -> Edit {
        changes.sort_by_key(|change| (change.start, change.end));
        let carets: Vec<Selection> = self
            .selections
            .items()
            .iter()
            .map(|selection| Selection::cursor(map_offset(selection.end(), &changes)))
            .collect();
        Edit::with_selections(
            changes,
            Selections::from_list(carets, self.selections.primary_index()),
        )
    }

    fn commit(&mut self, edit: Edit, kind: EditKind) -> Result<(), EditError> {
        if edit.changes.is_empty() {
            self.goal_column = None;
            self.selections = edit.selections;
            return Ok(());
        }
        let mut changes = edit.changes;
        changes.sort_by_key(|change| (change.start, change.end));
        let next_endings =
            update_line_endings(&self.buffer, &self.line_endings, &changes, self.line_ending);
        let removed: Vec<String> = changes
            .iter()
            .map(|change| self.buffer.slice(change.start, change.end))
            .collect();
        let before = self.selections.clone();
        self.buffer.apply(&changes)?;
        self.line_endings = next_endings;
        self.history.record(
            Transaction { changes, removed },
            kind,
            &before,
            &edit.selections,
        );
        self.selections = edit.selections;
        self.goal_column = None;
        self.occurrence_search = None;
        Ok(())
    }
}

fn update_line_endings(
    buffer: &Buffer,
    endings: &[LineEnding],
    changes: &[Change],
    fallback: LineEnding,
) -> Vec<LineEnding> {
    let mut updated = endings.to_vec();
    let mut ordered: Vec<&Change> = changes.iter().collect();
    ordered.sort_by_key(|change| std::cmp::Reverse(change.start));
    for change in ordered {
        let start = buffer.position_of(change.start);
        let end = buffer.position_of(change.end);
        let inserted_breaks = change.text.chars().filter(|ch| *ch == '\n').count();
        let preserve_end_line = change.end > change.start && end.column == 0;
        let suffix_start = if preserve_end_line {
            end.line
        } else {
            end.line.saturating_add(1)
        };
        let suffix = updated.get(suffix_start..).unwrap_or_default().to_vec();
        let existing_break = usize::from(
            !preserve_end_line
                && buffer
                    .line_end(end.line)
                    .is_some_and(|offset| offset < buffer.len_chars()),
        );
        let mut next = updated.get(..start.line).unwrap_or_default().to_vec();
        next.extend(std::iter::repeat_n(
            fallback,
            inserted_breaks + existing_break,
        ));
        next.extend(suffix);
        updated = next;
    }
    updated
}

fn target_offset(
    buffer: &Buffer,
    selection: Selection,
    motion: Motion,
    goal: Option<usize>,
    extend: bool,
) -> usize {
    if !extend && !selection.is_empty() {
        match motion {
            Motion::Left => return selection.start(),
            Motion::Right => return selection.end(),
            _ => {}
        }
    }
    let head = selection.head;
    match motion {
        Motion::Left => motion::grapheme_left(buffer, head),
        Motion::Right => motion::grapheme_right(buffer, head),
        Motion::WordLeft => motion::word_left(buffer, head),
        Motion::WordRight => motion::word_right(buffer, head),
        Motion::Home => motion::home(buffer, head),
        Motion::End => buffer
            .line_end(buffer.position_of(head).line)
            .unwrap_or(head),
        Motion::Up => motion::vertical(buffer, head, -1, goal.unwrap_or(0)),
        Motion::Down => motion::vertical(buffer, head, 1, goal.unwrap_or(0)),
        Motion::DocumentStart => 0,
        Motion::DocumentEnd => buffer.len_chars(),
    }
}
