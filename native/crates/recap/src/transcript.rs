//! What a saved agent session holds once it is read: its entries, the turns they group into, the cut a retry starts from, and the transcript document.

use dawsha_turns::handoff::strip_ansi;

/// The longest tool argument kept in a transcript; a longer one ends in an ellipsis.
pub const TOOL_ARG_MAX: usize = 120;
/// Session files larger than this are not read into a transcript.
pub const TRANSCRIPT_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// One line of a transcript: something a person said, something the agent said, or a tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    User(String),
    Assistant(String),
    Tool { name: String, arg: String },
}

/// What a session file yielded: its title, model, time span and entries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedSession {
    pub title: Option<String>,
    pub model: Option<String>,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub entries: Vec<Entry>,
}

/// Everything a transcript file says about one session or one terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptDoc {
    pub title: String,
    pub agent: String,
    pub model: Option<String>,
    pub project: String,
    pub folder: String,
    pub session_id: Option<String>,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub entries: Vec<Entry>,
    /// Terminal text, for a terminal with no session file; it replaces the conversation.
    pub scrollback: Option<String>,
    pub changes: Option<String>,
}

/// The file formats a transcript can be written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Html,
}

/// Who wrote a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
    User,
    Assistant,
}

/// Consecutive entries of one speaker; the tool calls the assistant made stay with its reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub speaker: Speaker,
    pub items: Vec<Entry>,
}

/// The text with ANSI escapes and C1 control characters removed.
pub fn clean_text(text: &str) -> String {
    strip_ansi(text)
        .chars()
        .filter(|c| !('\u{80}'..='\u{9f}').contains(c))
        .collect()
}

/// The text on one line with single spaces between words.
pub fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text cleaned and put on one line, cut to `limit` characters with an ellipsis when it is longer.
pub fn flat(text: &str, limit: usize) -> String {
    let one = collapse(&clean_text(text));
    if one.chars().count() > limit {
        let head: String = one.chars().take(limit.saturating_sub(1)).collect();
        format!("{head}…")
    } else {
        one
    }
}

/// Groups entries into turns; each run of one speaker is one turn, and tool calls belong to the assistant.
pub fn group_turns(entries: &[Entry]) -> Vec<Turn> {
    let mut turns: Vec<Turn> = Vec::new();
    for entry in entries {
        let speaker = match entry {
            Entry::User(_) => Speaker::User,
            Entry::Assistant(_) | Entry::Tool { .. } => Speaker::Assistant,
        };
        match turns.last_mut() {
            Some(last) if last.speaker == speaker => last.items.push(entry.clone()),
            _ => turns.push(Turn {
                speaker,
                items: vec![entry.clone()],
            }),
        }
    }
    turns
}

/// Everything said before the chosen user message, or None when that message is not in the entries.
/// `later_same` counts the later user messages with the same text, so the right one is picked.
pub fn cut_transcript(entries: &[Entry], text: &str, later_same: u64) -> Option<Vec<Entry>> {
    let wanted = collapse(text);
    let hits: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| matches!(entry, Entry::User(body) if collapse(body) == wanted))
        .map(|(index, _)| index)
        .collect();
    let back = usize::try_from(later_same).unwrap_or(usize::MAX);
    let index = hits.len().checked_sub(back.checked_add(1)?)?;
    let at = *hits.get(index)?;
    Some(entries[..at].to_vec())
}
