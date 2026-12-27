//! The pictures agents leave of a run: what a task looked like in the app, and what a finding looked like. An agent
//! names a path; Dawsha checks it, keeps a shrunk copy under a name of its own and never opens the path again.

use super::git;
use dawsha_orchestrator::steps::picture_id;
use dawsha_orchestrator::store::shot_file;
use image::ImageFormat;
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// The most pictures one run keeps on disk.
const FILES_MAX: usize = 300;
const CANNOT: &str = "The picture could not be kept.";

/// A picture an agent wants shown.
#[derive(Debug, Clone)]
pub struct Wanted {
    /// The Orchestrator's own folder.
    pub store: PathBuf,
    pub run: String,
    pub project: String,
    /// The worktree of the task that names the picture.
    pub worktree: String,
    /// The path as the agent wrote it.
    pub path: String,
}

/// Reads the picture from the task's folder or the temp folder and keeps a copy. Gives the copy's id. Reads and
/// writes the disk: never on the window's thread.
pub fn save(wanted: &Wanted) -> Result<String, String> {
    let prefix = git::prefix(&wanted.project)?;
    let folder = Path::new(&wanted.worktree).join(prefix);
    let picture = crate::tried::picture(&wanted.path, &folder, &std::env::temp_dir())?;
    let id = picture_id();
    let file = shot_file(&wanted.store, &wanted.run, &id).ok_or(CANNOT)?;
    let parent = file.parent().ok_or(CANNOT)?;
    std::fs::create_dir_all(parent).map_err(|_| CANNOT.to_string())?;
    let held = std::fs::read_dir(parent).map_or(0, Iterator::count);
    if held >= FILES_MAX {
        return Err("This work keeps enough pictures already.".into());
    }
    let mut out = Cursor::new(Vec::new());
    picture
        .into_rgb8()
        .write_to(&mut out, ImageFormat::Jpeg)
        .map_err(|_| CANNOT.to_string())?;
    std::fs::write(&file, out.into_inner()).map_err(|_| CANNOT.to_string())?;
    Ok(id)
}

/// Takes pictures that are no longer shown off the disk.
pub fn forget(store: &Path, run: &str, ids: &[String]) {
    for file in ids.iter().filter_map(|id| shot_file(store, run, id)) {
        let _ = std::fs::remove_file(file);
    }
}
