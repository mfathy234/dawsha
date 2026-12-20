//! Builds the transcript document for one session, or for a terminal with no session file, from what the caller has already read.

use crate::transcript::{ParsedSession, TranscriptDoc};

/// What the caller knows about the tab or session a transcript is for.
#[derive(Debug, Clone, Copy)]
pub struct DocRequest<'a> {
    pub agent_label: &'a str,
    pub project_name: &'a str,
    pub folder: &'a str,
    pub title: Option<&'a str>,
    /// Terminal text for a tab with no session file.
    pub scrollback: Option<&'a str>,
    /// The git change summary, when the caller read one.
    pub changes: Option<&'a str>,
}

/// A session file the caller found and read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSession {
    pub session_id: String,
    pub parsed: ParsedSession,
    /// When the file was last written, in milliseconds; the end time when the session has none of its own.
    pub modified_at: Option<i64>,
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.is_empty())
}

/// The document for a session, or for the terminal text when there is no session; None when there is neither.
pub fn build_transcript_doc(
    request: &DocRequest<'_>,
    loaded: Option<&LoadedSession>,
) -> Option<TranscriptDoc> {
    if loaded.is_none() && request.scrollback.is_none() {
        return None;
    }
    let base = TranscriptDoc {
        title: String::new(),
        agent: request.agent_label.to_string(),
        model: None,
        project: request.project_name.to_string(),
        folder: request.folder.to_string(),
        session_id: None,
        started_at: None,
        ended_at: None,
        entries: Vec::new(),
        scrollback: None,
        changes: request.changes.map(str::to_string),
    };
    let Some(loaded) = loaded else {
        let title = non_empty(request.title)
            .map(str::to_string)
            .unwrap_or_else(|| format!("{} terminal", request.agent_label));
        return Some(TranscriptDoc {
            title,
            scrollback: request.scrollback.map(str::to_string),
            ..base
        });
    };
    let title = non_empty(request.title)
        .map(str::to_string)
        .or_else(|| {
            loaded
                .parsed
                .title
                .clone()
                .filter(|title| !title.is_empty())
        })
        .unwrap_or_else(|| format!("{} session", request.agent_label));
    Some(TranscriptDoc {
        title,
        model: loaded.parsed.model.clone(),
        session_id: Some(loaded.session_id.clone()),
        started_at: loaded.parsed.started_at,
        ended_at: loaded.parsed.ended_at.or(loaded.modified_at),
        entries: loaded.parsed.entries.clone(),
        ..base
    })
}
