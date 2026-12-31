use super::GuideStep;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;
use std::path::{Path, PathBuf};

const FILE: &str = "review-guides.json";
const VERSION: u64 = 1;
const SAVED_MAX: usize = 50;
const BYTES_MAX: u64 = 2 * 1024 * 1024;

/// One saved guide for one pull request commit.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub key: String,
    pub head_sha: String,
    /// The agent and model, written as names a person can read.
    pub by: String,
    pub steps: Vec<GuideStep>,
    pub reviewed: Vec<usize>,
    /// Unix time in milliseconds.
    pub at: i64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FileData {
    version: u64,
    guides: Vec<Saved>,
}

/// Loads saved guides from the supplied data folder, keeping damaged data aside.
pub fn load(data_dir: &Path) -> Result<Vec<Saved>, String> {
    let path = path(data_dir)?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = std::fs::read(&path).map_err(read_error)?;
    if bytes.len() as u64 > BYTES_MAX {
        return Err(damaged(&path));
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| damaged(&path))?;
    if value.get("version").and_then(Value::as_u64) != Some(VERSION) {
        return Err(damaged(&path));
    }
    let file: FileData = serde_json::from_value(value).map_err(|_| damaged(&path))?;
    if file.guides.len() > SAVED_MAX || file.guides.iter().any(|guide| !valid(guide)) {
        return Err(damaged(&path));
    }
    Ok(file.guides)
}

/// Saves a guide and keeps the newest 50, in oldest-to-newest order.
pub fn save(data_dir: &Path, saved: &Saved) -> Result<(), String> {
    if !valid(saved) {
        return Err("The review guide could not be saved.".into());
    }
    let path = path(data_dir)?;
    let mut guides = load(data_dir)?;
    guides.retain(|guide| guide.key != saved.key);
    guides.push(saved.clone());
    guides.sort_by_key(|guide| guide.at);
    if guides.len() > SAVED_MAX {
        guides.drain(..guides.len() - SAVED_MAX);
    }
    let bytes = serde_json::to_vec_pretty(&FileData {
        version: VERSION,
        guides,
    })
    .map_err(|_| "The review guide could not be saved.".to_string())?;
    std::fs::create_dir_all(data_dir).map_err(save_error)?;
    dawsha_store::write_atomic(&path, &bytes).map_err(save_error)
}

fn path(data_dir: &Path) -> Result<PathBuf, String> {
    if !dawsha_core::local_path::is_local(data_dir)
        || !dawsha_core::local_path::stays_local(data_dir)
    {
        return Err("The review guide folder must be local.".into());
    }
    let path = data_dir.join(FILE);
    if !dawsha_core::local_path::is_local(&path) || !dawsha_core::local_path::stays_local(&path) {
        return Err("The review guide file must be local.".into());
    }
    Ok(path)
}

fn valid(saved: &Saved) -> bool {
    !saved.key.trim().is_empty()
        && !saved.head_sha.trim().is_empty()
        && !saved.by.trim().is_empty()
        && saved.steps.len() <= super::STEPS_MAX
        && saved.reviewed.iter().all(|step| *step < saved.steps.len())
}

fn read_error(error: io::Error) -> String {
    if error.kind() == io::ErrorKind::NotFound {
        "No review guides were saved yet.".into()
    } else {
        "The saved review guides could not be read.".into()
    }
}

fn save_error(_: io::Error) -> String {
    "The review guide could not be saved.".into()
}

fn damaged(path: &Path) -> String {
    let mut suffix = 0_u32;
    let aside = loop {
        let extension = if suffix == 0 {
            "json.damaged".to_string()
        } else {
            format!("json.damaged-{suffix}")
        };
        let candidate = path.with_extension(extension);
        if !candidate.exists() {
            break candidate;
        }
        suffix = suffix.saturating_add(1);
    };
    if std::fs::rename(path, &aside).is_ok() {
        "The saved review guides were damaged or newer and were kept aside.".into()
    } else {
        "The saved review guides were damaged or newer and could not be kept aside.".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_steps_and_review_marks_for_loading() {
        let data_dir = std::env::temp_dir().join(format!(
            "dawsha-review-guide-{}-{}",
            std::process::id(),
            crate::services::now_millis()
        ));
        let saved = Saved {
            key: "project#7".into(),
            head_sha: "head-one".into(),
            by: "Claude, Sonnet".into(),
            steps: vec![GuideStep {
                title: "Read the base".into(),
                sentences: vec!["This supports the rest.".into()],
                files: vec![super::super::GuideFile {
                    path: "src/lib.rs".into(),
                    start: 1,
                    end: 2,
                    remark: None,
                }],
            }],
            reviewed: vec![0],
            at: 7,
        };

        save(&data_dir, &saved).expect("save guide");
        assert_eq!(load(&data_dir).expect("load guide"), vec![saved]);
        std::fs::remove_dir_all(data_dir).expect("remove test folder");
    }
}
