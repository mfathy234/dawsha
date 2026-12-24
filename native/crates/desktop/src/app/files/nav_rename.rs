//! Rename preview construction and character-safe text edit application for Files.

use dawsha_editor::{Buffer, Position};
use dawsha_lsp::nav_extras::{ServerFileEdits, ServerLocation, TextEdit};
use std::path::Path;

/// One project file changed by a symbol rename preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePreview {
    /// Project-relative file path.
    pub path: String,
    /// Number of edits in this file.
    pub edit_count: usize,
    /// Original text used to detect changes since preview.
    pub original: String,
    /// Complete edited contents, kept until Apply is chosen.
    pub text: String,
}

/// Rename dialog and preview state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePreview {
    /// The name of a quick fix whose edits are previewed here; a rename has none.
    pub title: Option<String>,
    /// Current symbol name.
    pub old_name: String,
    /// Proposed symbol name.
    pub new_name: String,
    /// Files in the latest successful preview.
    pub files: Option<Vec<FilePreview>>,
    /// Preview validation or server error.
    pub error: Option<String>,
}

/// One changed line in a rename preview; absent sides represent inserted or removed lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineChange {
    /// Original line, or `None` when the preview adds a line.
    pub before: Option<String>,
    /// Replacement line, or `None` when the preview removes a line.
    pub after: Option<String>,
}

/// Returns each line whose text changed, including inserted and removed lines.
pub fn changed_lines(before: &str, after: &str) -> Vec<LineChange> {
    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();
    let Some(cells) = before_lines.len().checked_mul(after_lines.len()) else {
        return changed_lines_by_position(&before_lines, &after_lines);
    };
    if cells > 1_000_000 {
        return changed_lines_by_position(&before_lines, &after_lines);
    }
    let mut common = vec![vec![0; after_lines.len() + 1]; before_lines.len() + 1];
    for old in (0..before_lines.len()).rev() {
        for new in (0..after_lines.len()).rev() {
            common[old][new] = if before_lines[old] == after_lines[new] {
                common[old + 1][new + 1] + 1
            } else {
                common[old + 1][new].max(common[old][new + 1])
            };
        }
    }
    let mut changes = Vec::new();
    let mut removed = Vec::new();
    let mut added = Vec::new();
    let (mut old, mut new) = (0, 0);
    while old < before_lines.len() || new < after_lines.len() {
        if old < before_lines.len()
            && new < after_lines.len()
            && before_lines[old] == after_lines[new]
        {
            flush_line_changes(&mut changes, &mut removed, &mut added);
            old += 1;
            new += 1;
        } else if old < before_lines.len()
            && (new == after_lines.len() || common[old + 1][new] >= common[old][new + 1])
        {
            removed.push(before_lines[old].to_string());
            old += 1;
        } else if new < after_lines.len() {
            added.push(after_lines[new].to_string());
            new += 1;
        }
    }
    flush_line_changes(&mut changes, &mut removed, &mut added);
    changes
}

fn changed_lines_by_position(before: &[&str], after: &[&str]) -> Vec<LineChange> {
    (0..before.len().max(after.len()))
        .filter_map(|index| {
            let old = before.get(index).copied();
            let new = after.get(index).copied();
            (old != new).then(|| LineChange {
                before: old.map(str::to_string),
                after: new.map(str::to_string),
            })
        })
        .collect()
}

fn flush_line_changes(
    changes: &mut Vec<LineChange>,
    removed: &mut Vec<String>,
    added: &mut Vec<String>,
) {
    for index in 0..removed.len().max(added.len()) {
        changes.push(LineChange {
            before: removed.get(index).cloned(),
            after: added.get(index).cloned(),
        });
    }
    removed.clear();
    added.clear();
}

/// Applies server edits to text by Unicode character offsets, refusing invalid or overlapping ranges.
pub fn edited_text(text: &str, edits: &[TextEdit]) -> Result<String, String> {
    let buffer = Buffer::new(text);
    let mut changes = Vec::with_capacity(edits.len());
    for edit in edits {
        if edit.line == 0 || edit.column == 0 || edit.end_line == 0 || edit.end_column == 0 {
            return Err("The language server returned an invalid rename range.".to_string());
        }
        let start_line = usize::try_from(edit.line - 1)
            .map_err(|_| "The language server returned an invalid rename range.".to_string())?;
        let start_units = usize::try_from(edit.column - 1)
            .map_err(|_| "The language server returned an invalid rename range.".to_string())?;
        let end_line = usize::try_from(edit.end_line - 1)
            .map_err(|_| "The language server returned an invalid rename range.".to_string())?;
        let end_units = usize::try_from(edit.end_column - 1)
            .map_err(|_| "The language server returned an invalid rename range.".to_string())?;
        let start_line_length = buffer.line_len(start_line).unwrap_or(0);
        let end_line_length = buffer.line_len(end_line).unwrap_or(0);
        let start_max = buffer.utf16_column(Position {
            line: start_line,
            column: start_line_length,
        });
        let end_max = buffer.utf16_column(Position {
            line: end_line,
            column: end_line_length,
        });
        if start_line >= buffer.line_count()
            || end_line >= buffer.line_count()
            || start_units > start_max
            || end_units > end_max
        {
            return Err(
                "The language server returned a rename range outside the file.".to_string(),
            );
        }
        let start_column = buffer.column_from_utf16(start_line, start_units);
        let end_column = buffer.column_from_utf16(end_line, end_units);
        let start = buffer.offset_of(Position {
            line: start_line,
            column: start_column,
        });
        let end = buffer.offset_of(Position {
            line: end_line,
            column: end_column,
        });
        if end < start {
            return Err("The language server returned a reversed rename range.".to_string());
        }
        changes.push((start, end, edit.new_text.clone()));
    }
    changes.sort_by_key(|(start, end, _)| (*start, *end));
    if changes.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err("The language server returned overlapping rename edits.".to_string());
    }
    let mut characters: Vec<char> = text.chars().collect();
    for (start, end, replacement) in changes.into_iter().rev() {
        if end > characters.len() {
            return Err(
                "The language server returned a rename range outside the file.".to_string(),
            );
        }
        characters.splice(start..end, replacement.chars());
    }
    Ok(characters.into_iter().collect())
}

/// Converts grouped server edits to project-contained preview files.
pub fn preview_files(
    folder: &str,
    groups: &[ServerFileEdits],
    mut read: impl FnMut(&str) -> Result<String, String>,
) -> Result<Vec<FilePreview>, String> {
    let mut files = Vec::new();
    for group in groups {
        let location = ServerLocation {
            file: group.file.clone(),
            line: 1,
            column: 1,
            outside: false,
        };
        let path = super::nav::safe_hit(folder, &location)
            .map(|hit| hit.path)
            .ok_or_else(|| {
                "Rename includes files outside the project; no files were changed.".to_string()
            })?;
        if files.iter().any(|file: &FilePreview| file.path == path) {
            return Err("The language server returned duplicate rename files.".to_string());
        }
        let original = read(&path)?;
        let text = edited_text(&original, &group.edits)?;
        files.push(FilePreview {
            path,
            edit_count: group.edits.len(),
            original,
            text,
        });
    }
    Ok(files)
}

/// Resolves a project-relative file through `dawsha-files` before reading it.
pub fn read_project_file(folder: &str, path: &str) -> Result<String, String> {
    let (full, kind) = dawsha_files::existing_entry(folder, path)
        .map_err(|error| dawsha_files::describe(error, "Could not read a rename file."))?;
    if kind != dawsha_files::EntryKind::File {
        return Err("A rename target is not a file.".to_string());
    }
    std::fs::read_to_string(Path::new(&full))
        .map_err(|_| "Could not read a rename file.".to_string())
}
