//! The Files view's disk work: reading a file for the viewer, and the create, rename and delete of an explorer entry.
//! Every path is checked against the project before the disk is touched; deletes go to the Recycle Bin.

use crate::app::files::editor::EditorDocument;
use dawsha_editor::document::decode;
use dawsha_editor::{language_for_path, SyntaxHighlighter};
use dawsha_files::OpError;
use dawsha_files::{create_entry, describe, existing_entry, move_entry, EntryKind};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// The most bytes of a file the viewer reads; a bigger file shows only its first part.
pub const LARGE_BYTES: u64 = 5 * 1024 * 1024;
/// The bounded prefix shown for a large read-only editor tab.
pub const HEAD_BYTES: u64 = 2 * 1024 * 1024;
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
    let large = std::fs::metadata(&full)
        .map(|metadata| metadata.len() > LARGE_BYTES)
        .map_err(|_| "Could not read the file.".to_string())?;
    let mut bytes = if large {
        read_bytes(&full, HEAD_BYTES)?
    } else {
        std::fs::read(&full).map_err(|_| "Could not read the file.".to_string())?
    };
    if large && !bytes.starts_with(&[0xff, 0xfe]) && !bytes.starts_with(&[0xfe, 0xff]) {
        if let Some(last_break) = bytes.iter().rposition(|byte| *byte == b'\n') {
            bytes.truncate(last_break.saturating_add(1));
        }
        bytes = trim_partial_utf8(&bytes).to_vec();
    }
    let mut document = EditorDocument::from_bytes(&bytes, path).map_err(|error| match error {
        dawsha_editor::LoadError::Binary => BINARY_NOTE.to_string(),
        dawsha_editor::LoadError::NotText => ENCODING_NOTE.to_string(),
    })?;
    document.indent_rules =
        dawsha_editor::indent_rules(&dawsha_files::editor_config(folder, path)).unwrap_or_default();
    document.read_only = large;
    document.truncated = large;
    Ok(document)
}

/// Reads a project file as a user-selected text encoding.
pub fn read_editor_with_encoding(
    folder: &str,
    path: &str,
    encoding: &str,
) -> Result<EditorDocument, String> {
    let (full, kind) =
        existing_entry(folder, path).map_err(|error| describe(error, "Could not open it."))?;
    if kind == EntryKind::Folder {
        return Err("That is a folder, not a file.".to_string());
    }
    let large = std::fs::metadata(&full)
        .map(|metadata| metadata.len() > LARGE_BYTES)
        .map_err(|_| "Could not read the file.".to_string())?;
    let mut bytes = if large {
        read_bytes(&full, HEAD_BYTES)?
    } else {
        std::fs::read(&full).map_err(|_| "Could not read the file.".to_string())?
    };
    if large && encoding != "utf16le" && encoding != "utf16be" {
        if let Some(last_break) = bytes.iter().rposition(|byte| *byte == b'\n') {
            bytes.truncate(last_break.saturating_add(1));
        }
        if encoding == "utf8" {
            bytes = trim_partial_utf8(&bytes).to_vec();
        }
    }
    let mut document = EditorDocument::from_encoded_bytes(&bytes, path, encoding)?;
    document.indent_rules =
        dawsha_editor::indent_rules(&dawsha_files::editor_config(folder, path)).unwrap_or_default();
    document.read_only = large;
    document.truncated = large;
    Ok(document)
}

/// The length and content hash of a file as it was last read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskStamp {
    len: u64,
    hash: [u8; 32],
}

impl DiskStamp {
    pub fn of(bytes: &[u8]) -> Self {
        Self {
            len: bytes.len() as u64,
            hash: Sha256::digest(bytes).into(),
        }
    }
}

/// What a finished save put on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub text: String,
    pub stamp: DiskStamp,
}

/// Why nothing was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveFailure {
    /// The disk no longer holds what was expected: its content now, or None when the file is gone.
    Changed(Option<DiskStamp>),
    Failed(String),
}

/// An open file as it is on disk now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskFile {
    Present(Vec<u8>),
    Missing,
    Unreadable,
}

/// One open file's disk content, with the stamp its document had when the read started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskSeen {
    pub path: String,
    pub expected: DiskStamp,
    pub file: DiskFile,
}

pub fn read_disk(folder: &str, path: &str) -> DiskFile {
    match dawsha_files::existing_entry(folder, path) {
        Ok((full, EntryKind::File)) => {
            std::fs::read(full).map_or(DiskFile::Unreadable, DiskFile::Present)
        }
        Err(OpError::Missing(_)) => DiskFile::Missing,
        _ => DiskFile::Unreadable,
    }
}

pub fn read_open_files(folder: &str, open: Vec<(String, DiskStamp)>) -> Vec<DiskSeen> {
    open.into_iter()
        .map(|(path, expected)| DiskSeen {
            file: read_disk(folder, &path),
            path,
            expected,
        })
        .collect()
}

/// Writes the editor's current text using the project's `.editorconfig` rules, only while the disk still holds
/// `expected`; None means the file was seen to be deleted, and is created again only if it is still gone.
pub fn save_editor(
    folder: &str,
    path: &str,
    editor_bytes: &[u8],
    original: &str,
    expected: Option<DiskStamp>,
) -> Result<Saved, SaveFailure> {
    save_editor_with_encoding(folder, path, editor_bytes, original, expected, None)
}

/// Writes a file in the selected encoding while applying its `.editorconfig` rules.
pub fn save_editor_with_encoding(
    folder: &str,
    path: &str,
    editor_bytes: &[u8],
    original: &str,
    expected: Option<DiskStamp>,
    encoding: Option<&str>,
) -> Result<Saved, SaveFailure> {
    save_editor_with_encoding_and_bom(
        folder,
        path,
        editor_bytes,
        original,
        expected,
        encoding,
        encoding == Some("utf8bom"),
    )
}

/// Saves using the selected encoding and the document's original BOM state.
pub fn save_editor_with_encoding_and_bom(
    folder: &str,
    path: &str,
    editor_bytes: &[u8],
    original: &str,
    expected: Option<DiskStamp>,
    encoding: Option<&str>,
    has_bom: bool,
) -> Result<Saved, SaveFailure> {
    let failed = |message: &str| SaveFailure::Failed(message.to_string());
    let document = dawsha_editor::document::decode(editor_bytes)
        .map_err(|_| failed("Could not encode the file for saving."))?;
    let rules = dawsha_files::editor_config(folder, path);
    let output = dawsha_files::save_with_rules(&document.text, original, &rules);
    let normalized = dawsha_editor::document::decode(output.as_bytes())
        .map_err(|_| failed("Could not encode the file for saving."))?;
    let bytes = match encoding {
        Some(encoding) => crate::file_encoding::encode_with_bom(&output, encoding, has_bom)
            .map_err(|error| {
                SaveFailure::Failed(format!(
                    "{path} was not saved: {error} The file on disk is unchanged."
                ))
            })?,
        None => dawsha_editor::document::encode_with_endings(
            &normalized.text,
            document.encoding,
            &normalized.line_endings,
            normalized.line_ending,
        ),
    };
    match dawsha_files::existing_entry(folder, path) {
        Ok((_, EntryKind::Folder)) => return Err(failed("That is a folder, not a file.")),
        Ok((full, EntryKind::File)) => overwrite(&full, &bytes, expected)?,
        Err(OpError::Missing(_)) if expected.is_none() => {
            create_entry(folder, path, EntryKind::File).map_err(SaveFailure::Failed)?;
            let (full, _) = dawsha_files::existing_entry(folder, path)
                .map_err(|error| SaveFailure::Failed(describe(error, "Could not save it.")))?;
            overwrite(&full, &bytes, Some(DiskStamp::of(&[])))?;
        }
        Err(OpError::Missing(_)) => return Err(SaveFailure::Changed(None)),
        Err(error) => return Err(SaveFailure::Failed(describe(error, "Could not save it."))),
    }
    Ok(Saved {
        text: output,
        stamp: DiskStamp::of(&bytes),
    })
}

/// Checks and writes through one handle, so both see the same file.
fn overwrite(full: &Path, bytes: &[u8], expected: Option<DiskStamp>) -> Result<(), SaveFailure> {
    let failed = |_| SaveFailure::Failed("Could not save the file.".to_string());
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(full)
        .map_err(failed)?;
    let mut current = Vec::new();
    file.read_to_end(&mut current).map_err(failed)?;
    let found = DiskStamp::of(&current);
    if expected != Some(found) {
        return Err(SaveFailure::Changed(Some(found)));
    }
    // Growing the file first makes a full disk fail here, while the old text is still whole.
    if bytes.len() > current.len() && file.set_len(bytes.len() as u64).is_err() {
        let _ = file.set_len(current.len() as u64);
        return Err(SaveFailure::Failed(
            "Could not save the file. The disk may be full; the file was not changed.".to_string(),
        ));
    }
    file.seek(SeekFrom::Start(0)).map_err(failed)?;
    file.write_all(bytes).map_err(failed)?;
    file.set_len(bytes.len() as u64).map_err(failed)?;
    file.sync_all().map_err(failed)
}

/// What a folder of JSON files held when it was last read, so a save built from that read never
/// replaces or removes what another program wrote since.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceGuard(Arc<Mutex<Option<(PathBuf, DiskStamp)>>>);

pub const WORKSPACE_CHANGED: &str =
    "The HTTP workspace changed on disk, so nothing was saved. Reload it, then make the change again.";

impl WorkspaceGuard {
    pub fn remember(&self, root: &Path) {
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *seen = Some((root.to_path_buf(), tree_stamp(root)));
    }

    /// What `root` holds now, to be accepted once it has been read.
    pub(crate) fn stamp(root: &Path) -> DiskStamp {
        tree_stamp(root)
    }

    /// Takes `stamp` as the state the memory was read from.
    pub(crate) fn accept(&self, root: &Path, stamp: DiskStamp) {
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *seen = Some((root.to_path_buf(), stamp));
    }

    /// Whether another program changed `root` since it was read or written.
    pub(crate) fn changed(&self, root: &Path) -> bool {
        let seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        seen.as_ref()
            .is_some_and(|(folder, stamp)| folder == root && *stamp != tree_stamp(root))
    }

    /// Runs `write` only while `root` is as remembered, then remembers what it wrote.
    pub fn save(
        &self,
        root: &Path,
        write: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if seen
            .as_ref()
            .is_some_and(|(folder, stamp)| folder != root || *stamp != tree_stamp(root))
        {
            return Err(WORKSPACE_CHANGED.to_string());
        }
        write()?;
        *seen = Some((root.to_path_buf(), tree_stamp(root)));
        Ok(())
    }
}

fn tree_stamp(root: &Path) -> DiskStamp {
    let mut folders = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "json")
            {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut all = Vec::new();
    for path in files {
        all.extend_from_slice(path.to_string_lossy().as_bytes());
        let bytes = std::fs::read(&path).unwrap_or_default();
        all.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        all.extend_from_slice(&bytes);
    }
    DiskStamp::of(&all)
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
    trash::delete(&full).map_err(|_| {
        crate::system_words::on(
            "It could not be moved to the Recycle Bin.",
            "It could not be moved to the Trash.",
        )
        .to_string()
    })
}
