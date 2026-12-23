//! Timeline events and the helpers that merge, filter, search, and label them.

use crate::edit_change::EditChange;

/// What a timeline event is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineKind {
    Prompt,
    Reply,
    Read,
    Edit,
    Command,
    Test,
    Error,
    Approval,
    /// A change of the session's state, recorded by the window.
    State,
}

/// Whether an edit call is still pending, or the transcript recorded it as succeeded or failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditStatus {
    Pending,
    Succeeded,
    Failed,
}

/// One thing that happened in a session, with the time it happened.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineEvent {
    pub id: String,
    /// Milliseconds since the epoch.
    pub at: i64,
    pub kind: TimelineKind,
    /// The words shown for the event and searched by the search box.
    pub text: String,
    pub path: Option<String>,
    pub paths: Option<Vec<String>>,
    pub added: Option<u64>,
    pub removed: Option<u64>,
    /// The text an edit wrote, for finding its lines again.
    pub change: Option<EditChange>,
    pub edit_status: Option<EditStatus>,
    pub edit_completed_at: Option<i64>,
    pub command: Option<String>,
    pub passed: Option<u64>,
    pub failed: Option<u64>,
    pub ok: Option<bool>,
    pub allowed: Option<bool>,
}

impl TimelineEvent {
    /// An event with only its time, kind and text set; the id is assigned when the timeline is merged.
    pub fn new(at: i64, kind: TimelineKind, text: impl Into<String>) -> Self {
        Self {
            id: String::new(),
            at,
            kind,
            text: text.into(),
            path: None,
            paths: None,
            added: None,
            removed: None,
            change: None,
            edit_status: None,
            edit_completed_at: None,
            command: None,
            passed: None,
            failed: None,
            ok: None,
            allowed: None,
        }
    }

    /// Whether the event has the given kind.
    pub fn is_kind(&self, kind: TimelineKind) -> bool {
        self.kind == kind
    }
}

/// The filter buttons above the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineFilter {
    All,
    Prompts,
    Edits,
    Commands,
    Approvals,
    Tests,
}

impl TimelineFilter {
    fn kinds(self) -> Option<&'static [TimelineKind]> {
        match self {
            Self::All => None,
            Self::Prompts => Some(&[TimelineKind::Prompt]),
            Self::Edits => Some(&[TimelineKind::Edit]),
            Self::Commands => Some(&[TimelineKind::Command, TimelineKind::Test]),
            Self::Approvals => Some(&[TimelineKind::Approval]),
            Self::Tests => Some(&[TimelineKind::Test]),
        }
    }
}

/// The events a filter keeps, in their order.
pub fn filter_events(events: &[TimelineEvent], filter: TimelineFilter) -> Vec<TimelineEvent> {
    match filter.kinds() {
        None => events.to_vec(),
        Some(kinds) => events
            .iter()
            .filter(|event| kinds.contains(&event.kind))
            .cloned()
            .collect(),
    }
}

/// The last path segment, ignoring trailing separators.
pub fn basename(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
}

/// The path relative to the project folder when it lies inside it, with forward slashes.
pub fn relative_path(path: &str, folder: &str) -> String {
    let clean = path.replace('\\', "/");
    let root = folder.replace('\\', "/");
    let root = root.trim_end_matches('/');
    if !root.is_empty()
        && clean
            .to_lowercase()
            .starts_with(&format!("{}/", root.to_lowercase()))
    {
        return clean.get(root.len() + 1..).unwrap_or(&clean).to_string();
    }
    clean.strip_prefix("./").unwrap_or(&clean).to_string()
}

fn round_div(value: i64, unit: i64) -> i64 {
    (value + unit / 2) / unit
}

/// A duration as a short label such as "30s", "41m" or "2h 15m".
pub fn format_span(ms: i64) -> String {
    if ms < 60_000 {
        return if ms >= 1000 {
            format!("{}s", round_div(ms, 1000))
        } else {
            "0m".into()
        };
    }
    let minutes = round_div(ms, 60_000);
    if minutes < 60 {
        return format!("{minutes}m");
    }
    let hours = minutes / 60;
    let rest = minutes % 60;
    if rest == 0 {
        format!("{hours}h")
    } else {
        format!("{hours}h {rest}m")
    }
}

/// The words for a run of reads: the file's name for one file, otherwise the number of files.
pub fn read_text(paths: &[String]) -> String {
    let mut unique: Vec<&String> = Vec::new();
    for path in paths {
        if !unique.contains(&path) {
            unique.push(path);
        }
    }
    let count = unique.len().max(1);
    match unique.first() {
        Some(first) if count == 1 && !first.is_empty() => format!("Read {}", basename(first)),
        _ => format!("Read {count} files"),
    }
}

/// Merges the session log's events with the ones recorded locally, oldest first. Reads that follow each other collapse into one.
pub fn merge_timeline(log: &[TimelineEvent], local: &[TimelineEvent]) -> Vec<TimelineEvent> {
    let mut all: Vec<(usize, &TimelineEvent)> =
        log.iter().chain(local.iter()).enumerate().collect();
    all.sort_by(|a, b| a.1.at.cmp(&b.1.at).then(a.0.cmp(&b.0)));
    let mut out: Vec<TimelineEvent> = Vec::new();
    for (_, event) in all {
        if event.is_kind(TimelineKind::Read) {
            if let Some(last) = out
                .last_mut()
                .filter(|last| last.is_kind(TimelineKind::Read))
            {
                let mut paths = last.paths.clone().unwrap_or_default();
                paths.extend(event.paths.iter().flatten().cloned());
                last.text = read_text(&paths);
                last.paths = Some(paths);
                continue;
            }
        }
        out.push(event.clone());
    }
    out.into_iter()
        .enumerate()
        .map(|(index, mut event)| {
            event.id = index.to_string();
            event
        })
        .collect()
}

/// The lowercase, trimmed form of a search query.
pub fn needle(query: &str) -> String {
    query.trim().to_lowercase()
}

/// Every searchable word of an event: its text, path, command and paths, one per line.
pub fn event_search_text(event: &TimelineEvent) -> String {
    let mut parts: Vec<&str> = vec![event.text.as_str()];
    parts.extend(event.path.as_deref());
    parts.extend(event.command.as_deref());
    parts.extend(event.paths.iter().flatten().map(String::as_str));
    parts.join("\n")
}

/// The indexes of the events whose words contain the query, case-insensitively. An empty query matches nothing.
pub fn search_events(events: &[TimelineEvent], query: &str) -> Vec<usize> {
    let wanted = needle(query);
    if wanted.is_empty() {
        return Vec::new();
    }
    events
        .iter()
        .enumerate()
        .filter(|(_, event)| event_search_text(event).to_lowercase().contains(&wanted))
        .map(|(index, _)| index)
        .collect()
}

/// A piece of text, marked when it is a search match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPart {
    pub text: String,
    pub matched: bool,
}

/// Splits text around every case-insensitive match of the query, so the matches can be marked.
pub fn highlight_parts(text: &str, query: &str) -> Vec<TextPart> {
    let wanted = needle(query);
    let whole = || {
        vec![TextPart {
            text: text.to_string(),
            matched: false,
        }]
    };
    if wanted.is_empty() || text.is_empty() {
        return whole();
    }
    let lower = text.to_lowercase();
    if lower.len() != text.len() {
        return whole();
    }
    let mut parts = Vec::new();
    let mut from = 0;
    for (at, _) in lower.match_indices(&wanted) {
        let end = at + wanted.len();
        let (Some(before), Some(matched)) = (text.get(from..at), text.get(at..end)) else {
            return whole();
        };
        if !before.is_empty() {
            parts.push(TextPart {
                text: before.to_string(),
                matched: false,
            });
        }
        parts.push(TextPart {
            text: matched.to_string(),
            matched: true,
        });
        from = end;
    }
    match text.get(from..) {
        Some(rest) if !rest.is_empty() => parts.push(TextPart {
            text: rest.to_string(),
            matched: false,
        }),
        Some(_) => {}
        None => return whole(),
    }
    parts
}

/// The index of the next or previous match, wrapping around; None when there are no matches.
pub fn step_match(count: usize, current: isize, forward: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let Ok(current) = usize::try_from(current) else {
        return Some(if forward { 0 } else { count - 1 });
    };
    Some(if forward {
        (current + 1) % count
    } else {
        (current + count - 1) % count
    })
}
