//! What the Releases tab keeps for each project: the person's draft, a suggestion from a session, and the run.

use dawsha_devops::release::NOTES_LIMIT;
use dawsha_devops::release_run::Run;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FILE: &str = "releases.json";
const MAX_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct Suggestion {
    pub by: String,
    pub version: Option<String>,
    pub notes: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct Project {
    pub version: Option<String>,
    /// The notes as the person changed them; None shows the drafted ones.
    pub notes: Option<String>,
    /// Keep the branch: off by default, so a missing or damaged value deletes nothing that was not asked for.
    pub delete_branch: bool,
    /// The person chose a version the manifest does not say: `chosen/written`.
    pub accepted: Option<String>,
    pub suggestion: Option<Suggestion>,
    pub run: Option<Run>,
}

impl Project {
    /// A session's words wait beside the person's and replace nothing.
    pub fn suggest(&mut self, by: String, version: Option<String>, notes: &str) {
        self.suggestion = Some(Suggestion {
            by,
            version,
            notes: notes.chars().take(NOTES_LIMIT).collect(),
        });
    }

    /// The person's press on Use.
    pub fn use_suggestion(&mut self) {
        if let Some(suggestion) = self.suggestion.take() {
            self.notes = Some(suggestion.notes);
            if suggestion.version.is_some() {
                self.version = suggestion.version;
            }
        }
    }

    /// The release is out: the next one starts from a fresh draft.
    pub fn finish_draft(&mut self) {
        self.version = None;
        self.notes = None;
        self.accepted = None;
        self.suggestion = None;
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct Saved {
    pub projects: BTreeMap<String, Project>,
}

impl Saved {
    pub fn project(&self, folder: &str) -> Project {
        self.projects.get(folder).cloned().unwrap_or_default()
    }
}

pub fn path(user_data: &Path) -> PathBuf {
    user_data.join(FILE)
}

/// The kept releases. A damaged file is set aside and reads as nothing, so no run goes on from it.
pub fn read(path: &Path) -> Saved {
    let small = std::fs::metadata(path).is_ok_and(|meta| meta.len() <= MAX_BYTES);
    let found = small
        .then(|| std::fs::read(path).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    if found.is_none() && path.exists() {
        let _ = std::fs::rename(path, path.with_extension("damaged"));
    }
    found.unwrap_or_default()
}

/// Writes one snapshot; `order` keeps a slower, older write from landing on a newer one.
pub fn write(path: &Path, order: u64, saved: &Saved) -> Result<(), String> {
    static LAST: Mutex<u64> = Mutex::new(0);
    let failed = || "Could not save the release.".to_owned();
    let text = serde_json::to_vec(saved).map_err(|_| failed())?;
    let mut last = LAST.lock().unwrap_or_else(|held| held.into_inner());
    if order < *last {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|_| failed())?;
    }
    dawsha_store::write_atomic(path, &text).map_err(|_| failed())?;
    *last = order;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggestion_never_replaces_the_persons_words_by_itself() {
        let mut project = Project {
            notes: Some("Mine.".into()),
            ..Project::default()
        };
        project.suggest("Claude".into(), Some("2.0.0".into()), "Theirs.");
        assert_eq!(project.notes.as_deref(), Some("Mine."));
        assert_eq!(project.version, None);
        project.use_suggestion();
        assert_eq!(project.notes.as_deref(), Some("Theirs."));
        assert_eq!(project.suggestion, None);
    }
}
