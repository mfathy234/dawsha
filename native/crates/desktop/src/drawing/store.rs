//! One small JSON file per drawing. The id is checked before any path is built, links are refused,
//! reads are capped and a write never leaves half a file. Every call takes the folder.

use super::model::{Mark, ITEMS_MAX, NAME_MAX, POINTS_MAX};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const VERSION: u32 = 1;
pub const FILE_MAX: u64 = 8 * 1024 * 1024;
pub const ID_LEN: usize = 20;
const ALPHABET: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub version: u32,
    /// The note the drawing was made in; only its deletion may take the file.
    pub note: String,
    pub name: String,
    pub items: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Missing,
    Newer,
    Broken,
    Refused,
    /// An agent's note names a drawing that was not made in it.
    NotOwned,
    Io(String),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Missing => f.write_str("The drawing file is missing."),
            Fault::Newer => f.write_str("This drawing was made by a newer Dawsha."),
            Fault::Broken => f.write_str("The drawing file cannot be read."),
            Fault::Refused => f.write_str("The drawing file is not a plain file of Dawsha's."),
            Fault::NotOwned => f.write_str("This drawing was not made in this note."),
            Fault::Io(why) => write!(f, "The drawing file could not be used: {why}"),
        }
    }
}

fn io(error: std::io::Error) -> Fault {
    match error.kind() {
        std::io::ErrorKind::NotFound => Fault::Missing,
        _ => Fault::Io(error.to_string()),
    }
}

pub fn folder() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join("drawings")
}

pub fn valid_id(id: &str) -> bool {
    id.len() == ID_LEN && id.bytes().all(|b| ALPHABET.contains(&b))
}

pub fn new_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut random = std::collections::hash_map::RandomState::new().build_hasher();
    random.write_u64(NEXT.fetch_add(1, Ordering::Relaxed));
    let mut seed = sha2::Sha256::new();
    seed.update(random.finish().to_le_bytes());
    seed.update(std::process::id().to_le_bytes());
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    seed.update(since.map_or(0, |d| d.as_nanos()).to_le_bytes());
    seed.finalize()
        .iter()
        .take(ID_LEN)
        .map(|b| char::from(ALPHABET[usize::from(*b) % ALPHABET.len()]))
        .collect()
}

/// The file's path, once the id is sound and the folder is known to be on this PC.
fn file_of(folder: &Path, id: &str) -> Result<PathBuf, Fault> {
    if !valid_id(id) || !dawsha_core::local_path::stays_local(folder) {
        return Err(Fault::Refused);
    }
    Ok(folder.join(format!("{id}.json")))
}

/// The folder itself must be a real folder, not a link or junction.
fn check_folder(folder: &Path) -> Result<(), Fault> {
    let kind = std::fs::symlink_metadata(folder).map_err(io)?.file_type();
    (kind.is_dir() && !kind.is_symlink())
        .then_some(())
        .ok_or(Fault::Refused)
}

/// The file of `id`, proven to be a plain file inside the folder.
fn existing(folder: &Path, id: &str) -> Result<PathBuf, Fault> {
    let path = file_of(folder, id)?;
    check_folder(folder)?;
    let kind = std::fs::symlink_metadata(&path).map_err(io)?.file_type();
    if !kind.is_file() || kind.is_symlink() {
        return Err(Fault::Refused);
    }
    let real = path.canonicalize().map_err(io)?;
    let home = folder.canonicalize().map_err(io)?;
    (real.parent() == Some(home.as_path()))
        .then_some(path)
        .ok_or(Fault::Refused)
}

fn parse(bytes: &[u8]) -> Result<Saved, Fault> {
    #[derive(Deserialize)]
    struct Head {
        version: u32,
    }
    let head: Head = serde_json::from_slice(bytes).map_err(|_| Fault::Broken)?;
    if head.version > VERSION {
        return Err(Fault::Newer);
    }
    let saved: Saved = serde_json::from_slice(bytes).map_err(|_| Fault::Broken)?;
    let points: usize = saved.items.iter().map(Mark::points).sum();
    let sound = saved.items.len() <= ITEMS_MAX
        && points <= POINTS_MAX
        && saved.name.chars().count() <= NAME_MAX
        && saved.items.iter().all(Mark::valid);
    sound.then_some(saved).ok_or(Fault::Broken)
}

pub fn load(folder: &Path, id: &str) -> Result<Saved, Fault> {
    let path = existing(folder, id)?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(io)?
        .take(FILE_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 > FILE_MAX {
        return Err(Fault::Broken);
    }
    parse(&bytes)
}

fn write_new(temp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Writes the whole file beside the old one, then puts it in its place.
pub fn save(folder: &Path, id: &str, saved: &Saved) -> Result<(), Fault> {
    let path = file_of(folder, id)?;
    std::fs::create_dir_all(folder).map_err(io)?;
    check_folder(folder)?;
    if let Err(fault @ (Fault::Newer | Fault::Refused)) = load(folder, id) {
        return Err(fault);
    }
    let bytes = serde_json::to_vec(saved).map_err(|e| Fault::Io(e.to_string()))?;
    if bytes.len() as u64 > FILE_MAX {
        return Err(Fault::Io("it is too large".to_string()));
    }
    let temp = folder.join(format!(".{id}.{}.tmp", new_id()));
    let done = write_new(&temp, &bytes).and_then(|()| std::fs::rename(&temp, &path));
    done.map_err(|error| match std::fs::remove_file(&temp) {
        Err(left) if left.kind() != std::io::ErrorKind::NotFound => {
            Fault::Io(format!("{error}; a temporary file was left: {left}"))
        }
        _ => Fault::Io(error.to_string()),
    })
}

pub fn remove(folder: &Path, id: &str) -> Result<(), Fault> {
    std::fs::remove_file(existing(folder, id)?).map_err(io)
}
