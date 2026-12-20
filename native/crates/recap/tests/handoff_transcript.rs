//! Handoff transcript files: saving the chosen session under the handoffs folder, cutting it at a message, and which saved file a reveal may show.

use chrono::{Local, TimeZone};
use dawsha_recap::handoff_transcript::{
    reveal_handoff, write_handoff_transcript, HandoffTranscriptResult, ProjectRef,
};
use dawsha_recap::transcript::{Entry, TranscriptDoc};
use serde_json::json;
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let base = std::env::temp_dir().join(format!(
            "dawsha-recap-handoff-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).expect("scratch folder");
        Scratch(base)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn projects() -> Vec<ProjectRef> {
    vec![ProjectRef {
        id: "p1".to_string(),
        name: "Platforms".to_string(),
        folder: "C:\\work\\platforms".to_string(),
    }]
}

fn now() -> chrono::DateTime<Local> {
    Local
        .with_ymd_and_hms(2026, 11, 14, 15, 4, 5)
        .earliest()
        .expect("a local time that exists")
}

fn request(extra: serde_json::Value) -> serde_json::Value {
    let mut value = json!({"projectId": "p1", "agent": "claude", "sessionId": "abc-123"});
    if let (Some(base), Some(more)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in more {
            base.insert(key.clone(), item.clone());
        }
    }
    value
}

fn session_doc(entries: Vec<Entry>) -> TranscriptDoc {
    TranscriptDoc {
        title: "Fix the restore".to_string(),
        agent: "Claude Code".to_string(),
        model: None,
        project: "Platforms".to_string(),
        folder: "C:\\work\\platforms".to_string(),
        session_id: Some("abc-123".to_string()),
        started_at: None,
        ended_at: None,
        entries,
        scrollback: None,
        changes: Some(" a.ts | 1 +".to_string()),
    }
}

fn three_turns() -> Vec<Entry> {
    vec![
        Entry::User("restore the file".to_string()),
        Entry::Assistant("Done".to_string()),
        Entry::User("thanks".to_string()),
    ]
}

#[test]
fn saves_the_session_as_markdown_named_for_the_project_agent_and_time() {
    let scratch = Scratch::new("saves");
    let dir = scratch.path().join("handoffs");
    let result = write_handoff_transcript(
        &projects(),
        &dir,
        &request(json!({})),
        now(),
        |project, _, with_changes| {
            assert_eq!(project.folder, "C:\\work\\platforms");
            assert!(with_changes);
            Ok(Some(session_doc(three_turns())))
        },
    );
    let HandoffTranscriptResult::Saved { path } = result else {
        panic!("expected a saved transcript, got {result:?}");
    };
    assert_eq!(path.parent(), Some(dir.as_path()));
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("Platforms-claude-20261114-150405.md")
    );
    let text = fs::read_to_string(&path).expect("the saved file");
    assert!(text.starts_with("# Fix the restore\n"));
    assert!(text.contains("### User\n\n> restore the file"));
    assert!(text.contains("## Changes"));
}

#[test]
fn a_cut_keeps_what_was_said_before_the_message_and_leaves_out_the_changes() {
    let scratch = Scratch::new("cut");
    let dir = scratch.path().join("handoffs");
    let with_changes = Cell::new(None);
    let body = json!({"text": "thanks", "laterSame": 0});
    let result = write_handoff_transcript(
        &projects(),
        &dir,
        &request(json!({"cut": body})),
        now(),
        |_, _, flag| {
            with_changes.set(Some(flag));
            Ok(Some(session_doc(three_turns())))
        },
    );
    assert_eq!(with_changes.get(), Some(false));
    let HandoffTranscriptResult::Saved { path } = result else {
        panic!("expected a saved transcript, got {result:?}");
    };
    let text = fs::read_to_string(&path).expect("the saved file");
    assert!(text.contains("restore the file"));
    assert!(!text.contains("thanks"));
    assert!(!text.contains("## Changes"));
}

#[test]
fn a_cut_at_the_first_message_leaves_nothing_to_hand_off() {
    let scratch = Scratch::new("first");
    let result = write_handoff_transcript(
        &projects(),
        scratch.path(),
        &request(json!({"cut": {"text": "restore the file", "laterSame": 0}})),
        now(),
        |_, _, _| Ok(Some(session_doc(three_turns()))),
    );
    assert_eq!(result, HandoffTranscriptResult::NoSession);
}

#[test]
fn a_cut_on_a_message_that_is_not_in_the_conversation_is_an_error() {
    let scratch = Scratch::new("missing-cut");
    let result = write_handoff_transcript(
        &projects(),
        scratch.path(),
        &request(json!({"cut": {"text": "never said", "laterSame": 0}})),
        now(),
        |_, _, _| Ok(Some(session_doc(three_turns()))),
    );
    assert_eq!(
        result,
        HandoffTranscriptResult::Error {
            message: "That message is not in the saved conversation.".to_string()
        }
    );
}

#[test]
fn a_session_that_cannot_be_found_is_no_session() {
    let scratch = Scratch::new("none");
    let result = write_handoff_transcript(
        &projects(),
        scratch.path(),
        &request(json!({})),
        now(),
        |_, _, _| Ok(None),
    );
    assert_eq!(result, HandoffTranscriptResult::NoSession);
    assert!(!scratch
        .path()
        .join("Platforms-claude-20261114-150405.md")
        .exists());
}

#[test]
fn a_loader_failure_is_reported_as_an_error() {
    let scratch = Scratch::new("loader");
    let result = write_handoff_transcript(
        &projects(),
        scratch.path(),
        &request(json!({})),
        now(),
        |_, _, _| Err("The session file is too large.".to_string()),
    );
    assert_eq!(
        result,
        HandoffTranscriptResult::Error {
            message: "The session file is too large.".to_string()
        }
    );
}

#[test]
fn a_request_that_is_not_valid_or_names_an_unknown_project_is_refused() {
    let scratch = Scratch::new("refused");
    let never = |_: &ProjectRef,
                 _: &dawsha_turns::handoff_files::HandoffRequest,
                 _: bool|
     -> Result<Option<TranscriptDoc>, String> { panic!("the loader must not run") };
    let invalid = write_handoff_transcript(
        &projects(),
        scratch.path(),
        &json!({"projectId": "p1"}),
        now(),
        never,
    );
    assert_eq!(
        invalid,
        HandoffTranscriptResult::Error {
            message: "The handoff request was not valid.".to_string()
        }
    );
    let unknown = write_handoff_transcript(
        &projects(),
        scratch.path(),
        &json!({"projectId": "nope", "agent": "claude", "sessionId": "abc-123"}),
        now(),
        never,
    );
    assert_eq!(
        unknown,
        HandoffTranscriptResult::Error {
            message: "That project is not known.".to_string()
        }
    );
}

#[test]
fn reveal_shows_a_handoff_file_inside_the_folder() {
    let scratch = Scratch::new("reveal-inside");
    let dir = scratch.path().join("handoffs");
    fs::create_dir_all(&dir).expect("handoffs folder");
    let file = dir.join("Platforms-claude-20261114-150405.md");
    fs::write(&file, "# handoff\n").expect("handoff file");
    let shown = reveal_handoff(&dir, file.to_str().expect("a UTF-8 path")).expect("a path to show");
    assert_eq!(fs::canonicalize(&shown).ok(), fs::canonicalize(&file).ok());
}

#[test]
fn reveal_ignores_paths_outside_the_folder_folders_and_missing_files() {
    let scratch = Scratch::new("reveal-outside");
    let dir = scratch.path().join("handoffs");
    fs::create_dir_all(&dir).expect("handoffs folder");
    let outside = scratch.path().join("secret.md");
    fs::write(&outside, "private").expect("outside file");
    let outside_text = outside.to_str().expect("a UTF-8 path");
    assert_eq!(reveal_handoff(&dir, outside_text), None);
    assert_eq!(
        reveal_handoff(&dir, dir.to_str().expect("a UTF-8 path")),
        None
    );
    assert_eq!(reveal_handoff(&dir, ""), None);
    let missing = dir.join("gone.md");
    assert_eq!(
        reveal_handoff(&dir, missing.to_str().expect("a UTF-8 path")),
        None
    );
    assert_eq!(
        reveal_handoff(&scratch.path().join("never-made"), outside_text),
        None
    );
}

#[test]
fn reveal_keeps_arabic_file_names() {
    let scratch = Scratch::new("reveal-arabic");
    let dir = scratch.path().join("handoffs");
    fs::create_dir_all(&dir).expect("handoffs folder");
    let file = dir.join("مرحبا.md");
    fs::write(&file, "x").expect("handoff file");
    assert!(reveal_handoff(&dir, file.to_str().expect("a UTF-8 path")).is_some());
}
