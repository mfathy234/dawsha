//! Project instruction files: confined reads, checked saves, and default-editor opening.

use iced::widget::text_editor;
use iced::Task;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

/// Maximum instruction-file size, in bytes, matching Dawsha 1.
pub const MAX_BYTES: usize = 512 * 1024;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// State for the Settings screen's project instruction files.
#[derive(Debug, Default)]
pub struct State {
    /// Status of the two project instruction files.
    pub entries: Vec<Entry>,
    /// File currently shown in the editor.
    pub editing: Option<FileName>,
    /// Multiline editor content.
    pub editor: text_editor::Content,
    /// Content last read or saved, normalized to LF.
    pub original: String,
    /// Stamp from the last read or save.
    pub stamp: Option<Stamp>,
    /// Whether the original file used CRLF line endings.
    pub crlf: bool,
    /// External-change message shown next to Reload and Overwrite.
    pub conflict: Option<String>,
    /// General read, open or save error.
    pub error: Option<String>,
    /// True while the two file rows are being read.
    pub loading: bool,
    /// True while the named overwrite confirmation is open.
    pub confirm_overwrite: bool,
    /// True while the named discard confirmation is open.
    pub confirm_discard: bool,
    /// File to open after the person confirms discarding current edits.
    pub pending_open: Option<FileName>,
    /// Project folder to select after the person confirms discarding current edits.
    pub pending_folder: Option<String>,
    /// Exact normalized contents sent by the in-flight save.
    pub saving_content: Option<String>,
    /// Project folder that owns the open document.
    pub editing_folder: Option<String>,
    /// File currently being read into the editor, including its requested folder.
    pub opening: Option<(String, FileName)>,
    /// Editor text when the current read started, used to reject a late replacement.
    pub opening_text: Option<String>,
    /// Whether the discard question should reload the current document.
    pub pending_reload: bool,
}

/// One instruction file's status in Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The instruction file.
    pub name: FileName,
    /// Whether the file exists.
    pub exists: bool,
    /// File stamp when present.
    pub stamp: Option<Stamp>,
    /// Why the file could not be read, when present.
    pub error: Option<String>,
}

/// The folder whose files are shown: the Projects page's choice while it is open, else the saved project folder.
pub fn project_folder(app: &crate::app::App) -> Option<String> {
    if app.layout == crate::app::Layout::Projects && !app.show_settings {
        return app.pages.instructions.folder.clone();
    }
    app.settings.folder.clone()
}

/// Reads CLAUDE.md and AGENTS.md for the shown project folder.
pub fn load(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    let Some(folder) = project_folder(app) else {
        app.instructions.entries.clear();
        app.instructions.error =
            Some("Choose a project folder to manage its instruction files.".into());
        return Task::none();
    };
    app.instructions.loading = true;
    let read_folder = folder.clone();
    crate::work::perform(
        async move {
            [FileName::Claude, FileName::Agents]
                .into_iter()
                .map(|name| (name, read(Path::new(&read_folder), name)))
                .collect()
        },
        move |entries| crate::app::Msg::InstructionsLoadedFor { folder, entries },
    )
}

/// Starts reading one instruction file for the editor.
pub fn edit(app: &mut crate::app::App, name: FileName) -> Task<crate::app::Msg> {
    let Some(folder) = project_folder(app) else {
        app.instructions.error =
            Some("Choose a project folder to manage its instruction files.".into());
        return Task::none();
    };
    app.instructions.opening = Some((folder.clone(), name));
    app.instructions.opening_text = Some(app.instructions.editor.text());
    let read_folder = folder.clone();
    crate::work::perform(
        async move { read(Path::new(&read_folder), name) },
        move |result| crate::app::Msg::InstructionOpenedFor {
            folder,
            name,
            result,
        },
    )
}

/// Saves the editor after checking the file stamp.
pub fn save_task(app: &mut crate::app::App, overwrite: bool) -> Task<crate::app::Msg> {
    let Some(name) = app.instructions.editing else {
        return Task::none();
    };
    let Some(folder) = app.instructions.editing_folder.clone() else {
        return Task::none();
    };
    let content = with_eol(&app.instructions.editor.text(), app.instructions.crlf);
    let sent = to_lf(&content);
    app.instructions.saving_content = Some(sent.clone());
    let expected = app.instructions.stamp;
    let save_folder = folder.clone();
    crate::work::perform(
        async move {
            crate::instruction_files::save(
                Path::new(&save_folder),
                name,
                &content,
                expected,
                overwrite,
            )
        },
        move |result| crate::app::Msg::InstructionSavedFor {
            folder,
            name,
            sent,
            result,
        },
    )
}

/// Opens an instruction file in its default editor.
pub fn open_task(app: &crate::app::App, name: FileName) -> Task<crate::app::Msg> {
    let Some(folder) = project_folder(app) else {
        return Task::done(crate::app::Msg::InstructionOpenFailed(
            "Choose a project folder to manage its instruction files.".into(),
        ));
    };
    crate::work::perform(
        async move { open(Path::new(&folder), name) },
        crate::app::Msg::InstructionOpenedExternally,
    )
}

/// Replaces the editor and stamp with the supplied read result.
pub fn set_editor(state: &mut State, read: ReadResult) {
    state.editing = Some(read.name);
    state.crlf = detect_crlf(&read.content);
    state.original = to_lf(&read.content);
    state.editor = text_editor::Content::with_text(&state.original);
    state.stamp = read.stamp;
    state.conflict = None;
    state.error = None;
    state.saving_content = None;
    state.opening = None;
    state.opening_text = None;
}

/// Whether the editor has unsaved changes.
pub fn is_dirty(state: &State) -> bool {
    state.editing.is_some() && state.editor.text() != state.original
}

/// One of the two instruction files Dawsha exposes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileName {
    /// Instructions read by Claude Code.
    Claude,
    /// Instructions read by Codex CLI.
    Agents,
}

impl FileName {
    /// The on-disk filename.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "CLAUDE.md",
            Self::Agents => "AGENTS.md",
        }
    }
}

/// The file size and last modification time used to detect external edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// Last modification time in Unix milliseconds.
    pub modified_ms: u64,
    /// File size in bytes.
    pub size: u64,
}

/// The contents of an instruction file, or an empty editor state for a missing file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadResult {
    /// The selected file name.
    pub name: FileName,
    /// Whether the file exists.
    pub exists: bool,
    /// The exact UTF-8 file contents.
    pub content: String,
    /// The stamp to supply when saving.
    pub stamp: Option<Stamp>,
}

/// A checked save failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// The file changed since the editor read it.
    Changed(String),
    /// The file or project path is unsafe or not a regular file.
    Invalid(String),
    /// The edited content exceeds the supported size.
    TooLarge(String),
    /// Reading or writing failed.
    Io(String),
}

impl SaveError {
    /// A plain sentence suitable for the window.
    pub fn message(&self) -> &str {
        match self {
            Self::Changed(message)
            | Self::Invalid(message)
            | Self::TooLarge(message)
            | Self::Io(message) => message,
        }
    }
}

/// Reads one named instruction file inside the canonical project folder.
pub fn read(folder: &Path, name: FileName) -> Result<ReadResult, String> {
    let root = canonical_root(folder)?;
    let path = checked_target(&root, name).map_err(|error| error.message().to_string())?;
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ReadResult {
                name,
                exists: false,
                content: String::new(),
                stamp: None,
            });
        }
        Err(_) => return Err(format!("Could not read {}.", name.as_str())),
    };
    if !metadata.is_file() {
        return Err(format!("{} is not a regular file.", name.as_str()));
    }
    let max_bytes = bounded_u64(MAX_BYTES);
    if metadata.len() > max_bytes {
        return Err(format!(
            "{} is larger than 512 KB. Open it in an editor instead.",
            name.as_str()
        ));
    }
    let content = fs::read_to_string(&path)
        .map_err(|_| format!("Could not read {} as UTF-8 text.", name.as_str()))?;
    Ok(ReadResult {
        name,
        exists: true,
        content,
        stamp: Some(stamp(&metadata)),
    })
}

/// Saves content only when the file still matches the stamp from the last read.
pub fn save(
    folder: &Path,
    name: FileName,
    content: &str,
    expected: Option<Stamp>,
    overwrite: bool,
) -> Result<Stamp, SaveError> {
    let size = bounded_u64(content.len());
    let max_bytes = bounded_u64(MAX_BYTES);
    if size > max_bytes {
        return Err(SaveError::TooLarge(format!(
            "{} would be larger than 512 KB.",
            name.as_str()
        )));
    }
    let root = canonical_root(folder).map_err(SaveError::Invalid)?;
    let path = checked_target(&root, name)?;
    let current = match fs::metadata(&path) {
        Ok(metadata) if metadata.is_file() => Some(stamp(&metadata)),
        Ok(_) => {
            return Err(SaveError::Invalid(format!(
                "{} is not a regular file.",
                name.as_str()
            )))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => {
            return Err(SaveError::Io(format!(
                "Could not inspect {}.",
                name.as_str()
            )))
        }
    };
    if !overwrite && current != expected {
        return Err(SaveError::Changed(format!(
            "{} changed on disk since you opened it.",
            name.as_str()
        )));
    }
    save_atomic(&path, name, content)
}

fn save_atomic(path: &Path, name: FileName, content: &str) -> Result<Stamp, SaveError> {
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(
        ".{}.dawsha-{}-{sequence}.tmp",
        name.as_str(),
        std::process::id()
    ));
    if fs::write(&temp, content).is_err() {
        return Err(SaveError::Io(format!("Could not save {}.", name.as_str())));
    }
    if fs::rename(&temp, path).is_err() {
        let _ = fs::remove_file(&temp);
        return Err(SaveError::Io(format!("Could not save {}.", name.as_str())));
    }
    let metadata = fs::metadata(path)
        .map_err(|_| SaveError::Io(format!("Could not verify the saved {}.", name.as_str())))?;
    Ok(stamp(&metadata))
}

/// Opens an existing instruction file with the system's default editor.
pub fn open(folder: &Path, name: FileName) -> Result<(), String> {
    let root = canonical_root(folder)?;
    let path = checked_target(&root, name).map_err(|error| error.message().to_string())?;
    let metadata = fs::metadata(&path).map_err(|_| format!("Could not open {}.", name.as_str()))?;
    if !metadata.is_file() {
        return Err(format!("{} is not a regular file.", name.as_str()));
    }
    open_with_default_app(&path)
}

/// Converts CRLF and CR line endings into LF for an editor.
pub fn to_lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Restores the line-ending style observed in the opened file.
pub fn with_eol(text: &str, crlf: bool) -> String {
    let lf = to_lf(text);
    if crlf {
        lf.replace('\n', "\r\n")
    } else {
        lf
    }
}

fn detect_crlf(text: &str) -> bool {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count().saturating_sub(crlf);
    crlf > 0 && crlf >= lf
}

fn canonical_root(folder: &Path) -> Result<PathBuf, String> {
    let root = fs::canonicalize(folder)
        .map_err(|_| "That project folder could not be opened.".to_string())?;
    if !root.is_dir() {
        return Err("That project folder is not a folder.".into());
    }
    Ok(root)
}

fn checked_target(root: &Path, name: FileName) -> Result<PathBuf, SaveError> {
    let candidate = root.join(name.as_str());
    match fs::symlink_metadata(&candidate) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(candidate),
        Err(_) => Err(SaveError::Io(format!(
            "Could not inspect {}.",
            name.as_str()
        ))),
        Ok(_) => {
            let target = fs::canonicalize(&candidate).map_err(|_| {
                SaveError::Invalid(format!(
                    "{} is a link to a file that does not exist.",
                    name.as_str()
                ))
            })?;
            if !target.starts_with(root) {
                return Err(SaveError::Invalid(format!(
                    "{} links to a file outside the project, so Dawsha leaves it alone.",
                    name.as_str()
                )));
            }
            Ok(target)
        }
    }
}

fn stamp(metadata: &fs::Metadata) -> Stamp {
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| bounded_u64(duration.as_millis()));
    Stamp {
        modified_ms,
        size: metadata.len(),
    }
}

#[allow(clippy::manual_unwrap_or)]
fn bounded_u64(value: impl TryInto<u64>) -> u64 {
    match value.try_into() {
        Ok(converted) => converted,
        Err(_) => u64::MAX,
    }
}

#[cfg(windows)]
fn open_with_default_app(path: &Path) -> Result<(), String> {
    Command::new("explorer")
        .arg(crate::path_utils::plain_path(path))
        .spawn()
        .map(|_| ())
        .map_err(|_| "The instruction file could not be opened.".into())
}

#[cfg(target_os = "macos")]
fn open_with_default_app(path: &Path) -> Result<(), String> {
    Command::new("open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|_| "The instruction file could not be opened.".into())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_with_default_app(path: &Path) -> Result<(), String> {
    Command::new("xdg-open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|_| "The instruction file could not be opened.".into())
}
