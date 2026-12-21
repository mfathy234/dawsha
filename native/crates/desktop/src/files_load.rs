//! The Files view's disk work: reading a file for the viewer, and the create, rename and delete of an explorer entry.
//! Every path is checked against the project before the disk is touched; deletes go to the Recycle Bin.

use crate::app::files::editor::EditorDocument;
use dawsha_editor::document::decode;
use dawsha_editor::{language_for_path, SyntaxHighlighter};
use dawsha_files::{create_entry, describe, existing_entry, move_entry, EntryKind};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// The most bytes of a file the viewer reads; a bigger file shows only its first part.
pub const LARGE_BYTES: u64 = 5 * 1024 * 1024;
/// The most lines the viewer shows; the rest are left out so the window stays responsive.
pub const VIEW_LINES_MAX: usize = 4000;
/// The note for a file bigger than [`LARGE_BYTES`], as the Files view words it.
pub const LARGE_NOTE: &str = "This file is larger than 5 MB, so only its first part is shown.";
/// The note for a binary file.
pub const BINARY_NOTE: &str = "This is a binary file, so it is not shown here.";
/// The note for text that is not UTF-8. The viewer cannot pick another encoding yet.
pub const ENCODING_NOTE: &str = "This file isn't UTF-8, so it is not shown here.";

/// A file read for the viewer: its project-relative path, the lines shown and the note explaining what is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewFile {
    pub path: String,
    pub lines: Vec<String>,
    pub spans: Vec<Vec<dawsha_editor::Span>>,
    pub note: Option<String>,
}

fn read_bytes(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|_| "Could not open the file.".to_string())?;
    let mut bytes = Vec::new();
    file.take(limit)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read the file.".to_string())?;
    Ok(bytes)
}

/// Reads a project file for the viewer. Binary and non-UTF-8 files give no lines, only the note.
pub fn read_viewer(folder: &str, path: &str, dark: bool) -> Result<ViewFile, String> {
    let (full, kind) =
        existing_entry(folder, path).map_err(|error| describe(error, "Could not open it."))?;
    if kind == EntryKind::Folder {
        return Err("That is a folder, not a file.".to_string());
    }
    let large = std::fs::metadata(&full)
        .map(|meta| meta.len() > LARGE_BYTES)
        .map_err(|_| "Could not open the file.".to_string())?;
    let bytes = read_bytes(&full, LARGE_BYTES)?;
    let note_for = |note: &str| ViewFile {
        path: path.to_string(),
        lines: Vec::new(),
        spans: Vec::new(),
        note: Some(note.to_string()),
    };
    if bytes.contains(&0) {
        return Ok(note_for(BINARY_NOTE));
    }
    let decoded = match decode(&bytes) {
        Ok(document) => document,
        Err(_) if large => match decode(trim_partial_utf8(&bytes)) {
            Ok(document) => document,
            Err(_) => return Ok(note_for(ENCODING_NOTE)),
        },
        Err(dawsha_editor::LoadError::Binary) => return Ok(note_for(BINARY_NOTE)),
        Err(dawsha_editor::LoadError::NotText) => return Ok(note_for(ENCODING_NOTE)),
    };
    let mut lines: Vec<String> = decoded.text.lines().map(str::to_string).collect();
    let cut_lines = lines.len() > VIEW_LINES_MAX;
    lines.truncate(VIEW_LINES_MAX);
    let note = if large {
        Some(LARGE_NOTE.to_string())
    } else if cut_lines {
        Some(format!("Only the first {VIEW_LINES_MAX} lines are shown."))
    } else {
        None
    };
    let mut highlighter = SyntaxHighlighter::new(language_for_path(path), dark);
    highlighter.update(&lines, 0);
    let spans = (0..lines.len())
        .map(|line| highlighter.spans(line).to_vec())
        .collect();
    Ok(ViewFile {
        path: path.to_string(),
        lines,
        spans,
        note,
    })
}

/// Reads a complete text file for editing; folders, binary data, and invalid text are refused.
pub fn read_editor(folder: &str, path: &str) -> Result<EditorDocument, String> {
    let (full, kind) =
        existing_entry(folder, path).map_err(|error| describe(error, "Could not open it."))?;
    if kind == EntryKind::Folder {
        return Err("That is a folder, not a file.".to_string());
    }
    let bytes = std::fs::read(full).map_err(|_| "Could not read the file.".to_string())?;
    EditorDocument::from_bytes(&bytes, path).map_err(|error| match error {
        dawsha_editor::LoadError::Binary => BINARY_NOTE.to_string(),
        dawsha_editor::LoadError::NotText => ENCODING_NOTE.to_string(),
    })
}

/// Writes the editor's current text using the project's `.editorconfig` rules.
pub fn save_editor(
    folder: &str,
    path: &str,
    editor_bytes: &[u8],
    original: &str,
) -> Result<String, String> {
    let (full, kind) =
        existing_entry(folder, path).map_err(|error| describe(error, "Could not save it."))?;
    if kind == EntryKind::Folder {
        return Err("That is a folder, not a file.".to_string());
    }
    let document = dawsha_editor::document::decode(editor_bytes)
        .map_err(|_| "Could not encode the file for saving.".to_string())?;
    let rules = dawsha_files::editor_config(folder, path);
    let output = dawsha_files::save_with_rules(&document.text, original, &rules);
    let normalized = dawsha_editor::document::decode(output.as_bytes())
        .map_err(|_| "Could not encode the file for saving.".to_string())?;
    let bytes = dawsha_editor::document::encode_with_endings(
        &normalized.text,
        document.encoding,
        &normalized.line_endings,
        normalized.line_ending,
    );
    std::fs::write(full, bytes).map_err(|_| "Could not save the file.".to_string())?;
    Ok(output)
}

fn trim_partial_utf8(bytes: &[u8]) -> &[u8] {
    match std::str::from_utf8(bytes) {
        Ok(_) => bytes,
        Err(error) if error.error_len().is_none() => {
            bytes.get(..error.valid_up_to()).unwrap_or_default()
        }
        Err(_) => bytes,
    }
}

/// Creates an empty file or folder at a project-relative path. Refuses to overwrite.
pub fn create(folder: &str, path: &str, kind: EntryKind) -> Result<(), String> {
    create_entry(folder, path, kind)
}

/// Renames or moves an entry; `to` is the new project-relative path.
pub fn rename(folder: &str, from: &str, to: &str) -> Result<(), String> {
    move_entry(folder, from, to)
}

/// Sends an entry to the Recycle Bin. The path is checked to be inside the project first.
pub fn delete(folder: &str, path: &str) -> Result<(), String> {
    let (full, _) =
        existing_entry(folder, path).map_err(|error| describe(error, "Could not delete it."))?;
    trash::delete(&full).map_err(|_| "It could not be moved to the Recycle Bin.".to_string())
}
