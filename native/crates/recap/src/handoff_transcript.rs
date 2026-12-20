//! Saves a session transcript as a handoff file for the next agent, and works out which saved handoff a reveal may show.

use crate::transcript::{cut_transcript, TranscriptDoc};
use crate::transcript_render::render_markdown;
use chrono::{DateTime, Datelike, Local, Timelike};
use dawsha_turns::handoff_files::{
    handoff_file_name, parse_handoff_request, prune_handoffs, HandoffRequest, StampParts,
};
use std::fs;
use std::path::{Path, PathBuf};

/// A project the handoff may be taken from: the request names it by id, and its folder is never taken from the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
    pub folder: String,
}

/// What saving a handoff transcript ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandoffTranscriptResult {
    Saved { path: PathBuf },
    NoSession,
    Error { message: String },
}

const SAVE_FAILED: &str = "Could not save the transcript.";

fn stamp(now: DateTime<Local>) -> StampParts {
    StampParts {
        year: now.year(),
        month: now.month(),
        day: now.day(),
        hour: now.hour(),
        minute: now.minute(),
        second: now.second(),
    }
}

/// Writes the session transcript under `dir` as Markdown and returns its path. The project comes from `projects`, never from the caller.
/// `load` builds the transcript for the project and request; its flag is true when the changes summary should be included.
pub fn write_handoff_transcript(
    projects: &[ProjectRef],
    dir: &Path,
    value: &serde_json::Value,
    now: DateTime<Local>,
    load: impl FnOnce(&ProjectRef, &HandoffRequest, bool) -> Result<Option<TranscriptDoc>, String>,
) -> HandoffTranscriptResult {
    let Some(request) = parse_handoff_request(value) else {
        return HandoffTranscriptResult::Error {
            message: "The handoff request was not valid.".to_string(),
        };
    };
    let Some(project) = projects
        .iter()
        .find(|project| project.id == request.project_id)
    else {
        return HandoffTranscriptResult::Error {
            message: "That project is not known.".to_string(),
        };
    };
    let doc = match load(project, &request, request.cut.is_none()) {
        Ok(Some(doc)) => doc,
        Ok(None) => return HandoffTranscriptResult::NoSession,
        Err(message) => return HandoffTranscriptResult::Error { message },
    };
    let doc = match &request.cut {
        None => doc,
        Some(cut) => match cut_transcript(&doc.entries, &cut.text, cut.later_same) {
            None => {
                return HandoffTranscriptResult::Error {
                    message: "That message is not in the saved conversation.".to_string(),
                }
            }
            Some(entries) if entries.is_empty() => return HandoffTranscriptResult::NoSession,
            Some(entries) => TranscriptDoc {
                entries,
                changes: None,
                ..doc
            },
        },
    };
    let path = dir.join(handoff_file_name(&project.name, request.agent, stamp(now)));
    let saved = fs::create_dir_all(dir).and_then(|()| fs::write(&path, render_markdown(&doc)));
    if saved.is_err() {
        return HandoffTranscriptResult::Error {
            message: SAVE_FAILED.to_string(),
        };
    }
    let _ = prune_handoffs(dir);
    HandoffTranscriptResult::Saved { path }
}

/// The path to show in the file manager for a handoff file: it must be a file inside `dir`; anything else gives None.
pub fn reveal_handoff(dir: &Path, path: &str) -> Option<PathBuf> {
    if path.is_empty() {
        return None;
    }
    let root = fs::canonicalize(dir).ok()?;
    let full = fs::canonicalize(path).ok()?;
    if full == root || !full.starts_with(&root) {
        return None;
    }
    if !fs::metadata(&full).ok()?.is_file() {
        return None;
    }
    std::path::absolute(path).ok()
}
