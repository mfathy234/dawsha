//! Indentation: the indent unit and tab width from the `.editorconfig` rules, and the Tab and Shift+Tab edits that follow them.

use crate::buffer::{Buffer, Change, Position};
use crate::edit::Edit;
use crate::selection::{Selection, Selections};
use dawsha_files::{EditorConfigRules, IndentStyle};
use std::collections::BTreeSet;

const DEFAULT_TAB_SIZE: usize = 4;
const MAX_SIZE: u32 = 16;

/// What one indent step inserts, and how wide a tab stop is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndentRules {
    pub unit: String,
    pub tab_size: usize,
}

impl Default for IndentRules {
    fn default() -> Self {
        Self {
            unit: " ".repeat(DEFAULT_TAB_SIZE),
            tab_size: DEFAULT_TAB_SIZE,
        }
    }
}

fn sized(value: Option<u32>) -> Option<usize> {
    value
        .filter(|size| (1..=MAX_SIZE).contains(size))
        .and_then(|size| usize::try_from(size).ok())
}

/// The indent rules an `.editorconfig` asks for, or None when it says nothing about indentation.
/// Mirrors the Files view: a tab style indents with tabs, a space style with spaces of the indent size.
pub fn indent_rules(rules: &EditorConfigRules) -> Option<IndentRules> {
    let size = sized(rules.indent_size);
    let tab = sized(rules.tab_width);
    if rules.indent_style.is_none() && size.is_none() && tab.is_none() {
        return None;
    }
    if rules.indent_style == Some(IndentStyle::Tab) {
        return Some(IndentRules {
            unit: "\t".to_string(),
            tab_size: tab.or(size).unwrap_or(DEFAULT_TAB_SIZE),
        });
    }
    let width = size.or(tab).unwrap_or(DEFAULT_TAB_SIZE);
    Some(IndentRules {
        unit: " ".repeat(width),
        tab_size: tab.unwrap_or(width),
    })
}

/// The Tab key: a caret inserts up to the next tab stop, and selected lines each gain one indent unit.
pub fn indent(buffer: &Buffer, selections: &Selections, rules: &IndentRules) -> Edit {
    if let [only] = selections.items() {
        if only.is_empty() {
            return caret_indent(buffer, *only, rules);
        }
    }
    let lines = selected_lines(buffer, selections);
    let changes = lines
        .iter()
        .filter_map(|&line| buffer.line_start(line))
        .map(|offset| Change {
            start: offset,
            end: offset,
            text: rules.unit.clone(),
        })
        .collect();
    Edit::following(selections, changes)
}

/// The Shift+Tab key: each selected line loses one indent unit, a tab or up to a tab stop of leading spaces.
pub fn outdent(buffer: &Buffer, selections: &Selections, rules: &IndentRules) -> Edit {
    let changes: Vec<Change> = selected_lines(buffer, selections)
        .into_iter()
        .filter_map(|line| {
            let start = buffer.line_start(line)?;
            let text = buffer.line(line)?;
            let remove = leading_to_remove(&text, rules);
            (remove > 0).then(|| Change {
                start,
                end: start + remove,
                text: String::new(),
            })
        })
        .collect();
    Edit::following(selections, changes)
}

fn caret_indent(buffer: &Buffer, caret: Selection, rules: &IndentRules) -> Edit {
    let position = buffer.position_of(caret.head);
    let text = if rules.unit == "\t" {
        "\t".to_string()
    } else {
        let tab = rules.tab_size.max(1);
        " ".repeat(tab - position.column % tab)
    };
    let change = Change {
        start: caret.head,
        end: caret.head,
        text: text.clone(),
    };
    let at = caret.head + text.chars().count();
    Edit::with_selections(vec![change], Selections::at(at))
}

fn leading_to_remove(text: &str, rules: &IndentRules) -> usize {
    if text.starts_with('\t') {
        return 1;
    }
    let spaces = text.chars().take_while(|&ch| ch == ' ').count();
    spaces.min(rules.tab_size)
}

/// The lines a selection touches. A selection that ends at the start of a line leaves that line out.
fn selected_lines(buffer: &Buffer, selections: &Selections) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    for selection in selections.items() {
        let from: Position = buffer.position_of(selection.start());
        let to: Position = buffer.position_of(selection.end());
        let last = if to.column == 0 && to.line > from.line {
            to.line - 1
        } else {
            to.line
        };
        lines.extend(from.line..=last);
    }
    lines
}
