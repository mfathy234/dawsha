//! The edits and commits of one session, out of its log.

use crate::agy;
use crate::timeline::{EditStatus, TimelineEvent, TimelineKind};
use crate::transcript::{parse_time, records};
use crate::{EditChange, EditPiece, LocatableEdit};
use serde_json::Value;

/// How a commit is told apart from other commands.
const COMMIT: &str = "git commit";

/// What one session did that matters to a shared file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionEdits {
    /// The path as the agent gave it, and the edit. Oldest first.
    pub edits: Vec<(String, LocatableEdit)>,
    pub committed_at: Option<i64>,
}

/// The finished edits and the last commit on a Claude or Codex timeline.
pub fn from_events(events: &[TimelineEvent]) -> SessionEdits {
    let mut out = SessionEdits::default();
    for event in events {
        if event.is_kind(TimelineKind::Edit) {
            let finished = event.edit_status == Some(EditStatus::Succeeded);
            let path = event.path.as_ref().filter(|path| !path.is_empty());
            if let Some(path) = path.filter(|_| finished) {
                let edit = LocatableEdit {
                    at: event.at,
                    change: event.change.clone(),
                };
                out.edits.push((path.clone(), edit));
            }
            continue;
        }
        let commits = event
            .command
            .as_deref()
            .is_some_and(|command| command.contains(COMMIT));
        if commits && event.ok != Some(false) {
            out.committed_at = out.committed_at.max(Some(event.at));
        }
    }
    out
}

fn agy_piece(source: &Value) -> Option<(EditPiece, String)> {
    let text = |key: &str| source.get(key).and_then(Value::as_str).unwrap_or("");
    let written = text("ReplacementContent");
    (!written.is_empty()).then(|| {
        let piece = EditPiece {
            text: written.to_string(),
            ..EditPiece::default()
        };
        (piece, text("TargetContent").to_string())
    })
}

/// What an Antigravity call wrote; None when its arguments do not say.
fn agy_change(call: &agy::AgyCall) -> Option<EditChange> {
    let whole = call.text("CodeContent");
    if !whole.is_empty() {
        return Some(EditChange {
            pieces: vec![EditPiece {
                text: whole.to_string(),
                ..EditPiece::default()
            }],
            whole: true,
            ..EditChange::default()
        });
    }
    let chunks = call.args.get("ReplacementChunks").and_then(Value::as_array);
    let found: Vec<(EditPiece, String)> = match chunks {
        Some(chunks) => chunks.iter().filter_map(agy_piece).collect(),
        None => agy_piece(&Value::Object(call.args.clone()))
            .into_iter()
            .collect(),
    };
    if found.is_empty() {
        return None;
    }
    let (pieces, replaced) = found.into_iter().unzip();
    Some(EditChange {
        pieces,
        replaced,
        ..EditChange::default()
    })
}

/// The edits of an Antigravity transcript.
pub fn from_agy(log: &str) -> SessionEdits {
    let mut out = SessionEdits::default();
    for record in records(log) {
        let Some(at) = record["created_at"].as_str().and_then(parse_time) else {
            continue;
        };
        for call in agy::calls(&record) {
            let name = call.name.to_ascii_lowercase();
            if name == "run_command" && call.text("CommandLine").contains(COMMIT) {
                out.committed_at = out.committed_at.max(Some(at));
            }
            let writes = ["edit", "replace", "write", "create"]
                .iter()
                .any(|word| name.contains(word));
            if !writes || call.path().is_empty() {
                continue;
            }
            let edit = LocatableEdit {
                at,
                change: agy_change(&call),
            };
            out.edits.push((call.path().to_string(), edit));
        }
    }
    out
}
