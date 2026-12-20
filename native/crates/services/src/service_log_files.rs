//! Reads the log file a service writes, from its tail and then only what was appended (main/serviceLogFiles.ts).
//! The file identity and hard-link checks of the Electron code need unsafe Win32 calls, so this port checks that the path is a plain
//! file that is not a symlink and that its canonical location has not moved between checks.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{ServiceError, ServiceResult};
use crate::numeric::count_to_f64;
use crate::patterns::LOG_FILE_NAME_RE;
use crate::run_paths::plain_path;

/// The most a read returns from the end of a file.
pub const TAIL_BYTES: u64 = 128 * 1024;
const MAX_SELECTIONS: usize = 32;
const SAMPLE_BYTES: usize = 128;
const LONG_CHUNK: usize = 8192;

/// A chunk of appended text and the offset to ask from next time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogChunk {
    pub output: String,
    pub offset: u64,
    pub reset: bool,
}

/// A log file the user picked, identified for the interface by `id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedLog {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
struct Selection {
    owner: u32,
    path: PathBuf,
}

/// Holds the logs the user selected, each tied to the window that picked it.
#[derive(Debug, Default)]
pub struct ServiceLogFiles {
    selected: Mutex<Vec<(String, Selection)>>,
}

fn lock(mutex: &Mutex<Vec<(String, Selection)>>) -> MutexGuard<'_, Vec<(String, Selection)>> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A path the log reader will open: absolute, not a UNC share, and a drive path on Windows.
pub fn local_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.len() >= 2
        && (bytes[0] == b'\\' || bytes[0] == b'/')
        && (bytes[1] == b'\\' || bytes[1] == b'/')
    {
        return false;
    }
    if !Path::new(path).is_absolute() {
        return false;
    }
    if !cfg!(windows) {
        return true;
    }
    bytes.len() >= 4
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
        && !path[3..].contains(':')
}

fn regular_file(path: &Path) -> ServiceResult<fs::Metadata> {
    let info = fs::symlink_metadata(path)?;
    if !info.is_file() {
        return Err(ServiceError::new("Not a regular log file"));
    }
    Ok(info)
}

/// True when the first bytes look like UTF-16LE: a byte order mark, or many zero high bytes.
pub fn utf16le(sample: &[u8]) -> bool {
    if sample.len() >= 2 && sample[0] == 0xff && sample[1] == 0xfe {
        return true;
    }
    let zeros = sample
        .iter()
        .skip(1)
        .step_by(2)
        .filter(|b| **b == 0)
        .count();
    count_to_f64(zeros) > count_to_f64(sample.len()) / 5.0
}

fn sample_len(size: u64) -> usize {
    usize::try_from(size.min(u64::try_from(SAMPLE_BYTES).unwrap_or(u64::MAX)))
        .unwrap_or(SAMPLE_BYTES)
}

fn read_at(file: &mut File, offset: u64, buffer: &mut [u8]) -> ServiceResult<usize> {
    file.seek(SeekFrom::Start(offset))?;
    Ok(file.read(buffer)?)
}

fn decode(bytes: &[u8], wide: bool) -> String {
    if wide {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// The last `TAIL_BYTES` of a file as text, starting on a character boundary and without a byte order mark.
fn tail(file: &mut File, size: u64) -> ServiceResult<String> {
    let mut sample = vec![0u8; sample_len(size)];
    let header = read_at(file, 0, &mut sample)?;
    let wide = utf16le(&sample[..header]);
    let end = if wide { size - size % 2 } else { size };
    let start = end.saturating_sub(TAIL_BYTES);
    let mut bytes = vec![0u8; usize::try_from(end - start).unwrap_or(0)];
    let read = read_at(file, start, &mut bytes)?;
    let mut offset = 0;
    if start > 0
        && wide
        && read >= 2
        && (u16::from_le_bytes([bytes[0], bytes[1]]) & 0xfc00) == 0xdc00
    {
        offset = 2;
    }
    if start > 0 && !wide {
        while offset < read && (bytes[offset] & 0xc0) == 0x80 {
            offset += 1;
        }
    }
    let text = decode(&bytes[offset.min(read)..read], wide);
    Ok(text
        .strip_prefix('\u{FEFF}')
        .map(str::to_string)
        .unwrap_or(text))
}

/// Length of the prefix of `bytes` that ends after its last newline, so a half-written line waits for the next read.
pub fn complete_lines(bytes: &[u8], wide: bool) -> usize {
    let step = if wide { 2 } else { 1 };
    let mut index = bytes.len().checked_sub(step);
    while let Some(position) = index {
        let newline =
            bytes.get(position) == Some(&0x0a) && (!wide || bytes.get(position + 1) == Some(&0));
        if newline {
            return position + step;
        }
        index = position.checked_sub(step);
    }
    0
}

fn open_checked(path: &Path) -> ServiceResult<(File, fs::Metadata)> {
    regular_file(path)?;
    if plain_path(fs::canonicalize(path)?) != path {
        return Err(ServiceError::new("Log path changed"));
    }
    let file = File::open(path)?;
    let info = file.metadata()?;
    if !info.is_file() {
        return Err(ServiceError::new("Log changed during open"));
    }
    Ok((file, info))
}

/// Reads only what was appended since `offset`. A first read, a truncation or a long gap starts again from the tail.
pub fn read_from(path: &Path, offset: Option<u64>) -> ServiceResult<LogChunk> {
    let (mut file, info) = open_checked(path)?;
    let size = info.len();
    let Some(from) = offset.filter(|from| *from <= size && size - from <= TAIL_BYTES) else {
        return Ok(LogChunk {
            output: tail(&mut file, size)?,
            offset: size,
            reset: true,
        });
    };
    if size == from {
        return Ok(LogChunk {
            output: String::new(),
            offset: from,
            reset: false,
        });
    }
    let mut sample = vec![0u8; sample_len(size)];
    let header = read_at(&mut file, 0, &mut sample)?;
    let wide = utf16le(&sample[..header]);
    let mut bytes = vec![0u8; usize::try_from(size - from).unwrap_or(0)];
    let read = read_at(&mut file, from, &mut bytes)?;
    let usable = if wide { read - read % 2 } else { read };
    let chunk = &bytes[..usable];
    let keep = match complete_lines(chunk, wide) {
        0 if chunk.len() > LONG_CHUNK => chunk.len(),
        lines => lines,
    };
    Ok(LogChunk {
        output: decode(&chunk[..keep], wide),
        offset: from + u64::try_from(keep).unwrap_or(0),
        reset: false,
    })
}

/// The last part of a log, reopened on each call so rotation is followed.
pub fn read_tail(path: &Path) -> ServiceResult<String> {
    let (mut file, info) = open_checked(path)?;
    tail(&mut file, info.len())
}

fn tokens(command: &str) -> Vec<String> {
    let chars: Vec<char> = command.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '"' {
            if let Some(close) = chars[i + 1..]
                .iter()
                .position(|c| *c == '"')
                .filter(|p| *p > 0)
            {
                out.push(chars[i + 1..i + 1 + close].iter().collect());
                i += close + 2;
                continue;
            }
            i += 1;
        } else if chars[i].is_whitespace() {
            i += 1;
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '"' {
                i += 1;
            }
            out.push(chars[start..i].iter().collect());
        }
    }
    out
}

fn millis(time: SystemTime) -> f64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| (d.as_secs_f64() * 1000.0).round())
        .unwrap_or(0.0)
}

fn newest_log_in(
    folder: &Path,
    newest: &mut f64,
    candidate: &mut Option<PathBuf>,
) -> ServiceResult<()> {
    if !fs::symlink_metadata(folder)?.is_dir()
        || !local_path(&plain_path(fs::canonicalize(folder)?).to_string_lossy())
    {
        return Ok(());
    }
    let Some(pattern) = LOG_FILE_NAME_RE.as_ref() else {
        return Ok(());
    };
    let mut names: Vec<PathBuf> = fs::read_dir(folder)?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_ok_and(|kind| kind.is_file())
                && pattern.is_match(&entry.file_name().to_string_lossy())
        })
        .map(|entry| entry.path())
        .collect();
    let start = names.len().saturating_sub(128);
    names.drain(..start);
    for path in names {
        let Ok(info) = regular_file(&path) else {
            continue;
        };
        let modified = info.modified().map(millis).unwrap_or(0.0);
        if modified > *newest {
            *newest = modified;
            *candidate = Some(path);
        }
    }
    Ok(())
}

/// Suggests the log of a service from its command line: `<bin parent>/logs` or `<bin>/../logs`, newest file first. A hint only.
pub fn suggest_log(command: &str) -> Option<PathBuf> {
    let parts = tokens(command);
    let first = parts.first()?;
    let file_name = Path::new(first)
        .file_name()?
        .to_string_lossy()
        .to_lowercase();
    let app = if file_name == "dotnet" || file_name == "dotnet.exe" {
        parts.get(1)?
    } else {
        first
    };
    if !local_path(app) {
        return None;
    }
    let output = Path::new(app).parent()?;
    let bin = output.parent()?.parent()?;
    if bin.file_name()?.to_string_lossy().to_lowercase() != "bin" {
        return None;
    }
    let mut newest = 0.0;
    let mut candidate = None;
    for root in [bin.parent()?, output] {
        let _ = newest_log_in(&root.join("logs"), &mut newest, &mut candidate);
    }
    candidate
}

impl ServiceLogFiles {
    /// Creates an empty selection set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Remembers a log the user picked for `owner`, storing its canonical path. Returns `None` for anything unreadable or non-local.
    pub fn select(&self, owner: u32, path: &str) -> Option<SelectedLog> {
        if !local_path(path) {
            return None;
        }
        let given = Path::new(path);
        regular_file(given).ok()?;
        let canonical = plain_path(fs::canonicalize(given).ok()?);
        if !local_path(&canonical.to_string_lossy()) {
            return None;
        }
        let id = crate::run_processes::new_run_id();
        let mut selected = lock(&self.selected);
        selected.push((
            id.clone(),
            Selection {
                owner,
                path: canonical,
            },
        ));
        while selected.len() > MAX_SELECTIONS {
            selected.remove(0);
        }
        Some(SelectedLog {
            id,
            name: given.file_name()?.to_string_lossy().into_owned(),
        })
    }

    fn path_for(&self, owner: u32, id: &str) -> Option<PathBuf> {
        lock(&self.selected)
            .iter()
            .find(|(known, selection)| known == id && selection.owner == owner)
            .map(|(_, selection)| selection.path.clone())
    }

    /// The last part of a selected log, or a sentence saying why it cannot be read.
    pub fn read(&self, owner: u32, id: &str) -> Result<String, ServiceError> {
        let path = self
            .path_for(owner, id)
            .ok_or_else(|| ServiceError::new("Choose the log file again."))?;
        read_tail(&path).map_err(|_| ServiceError::new("Could not read the selected log file."))
    }

    /// Only what was appended to a selected log since `offset`.
    pub fn read_new(
        &self,
        owner: u32,
        id: &str,
        offset: Option<u64>,
    ) -> Result<LogChunk, ServiceError> {
        let path = self
            .path_for(owner, id)
            .ok_or_else(|| ServiceError::new("Choose the log file again."))?;
        read_from(&path, offset)
            .map_err(|_| ServiceError::new("Could not read the selected log file."))
    }

    /// Forgets a selection, but only for the window that made it.
    pub fn release(&self, owner: u32, id: &str) {
        lock(&self.selected)
            .retain(|(known, selection)| !(known == id && selection.owner == owner));
    }
}
