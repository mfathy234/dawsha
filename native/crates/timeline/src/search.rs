//! Searches the events of many sessions for a query, stopping at a group limit or when cancelled.

use crate::timeline::{
    filter_events, highlight_parts, merge_timeline, needle, search_events, TextPart, TimelineEvent,
    TimelineFilter, TimelineKind,
};

/// Hits shown per session.
pub const SEARCH_HITS_SHOWN: usize = 3;
/// Sessions with matches a search collects before it says there is more.
pub const SEARCH_MAX_GROUPS: usize = 50;
const SNIPPET_RADIUS: usize = 48;

/// One matching event, with a snippet of its text around the match.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub at: i64,
    pub kind: TimelineKind,
    /// The event's own text, used to find it again in the session's timeline.
    pub text: String,
    pub snippet: Vec<TextPart>,
}

/// The matching events of one session, with how many there were in all.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionHits<S> {
    pub session: S,
    pub hits: Vec<SearchHit>,
    pub total: usize,
}

/// The first few matches of one event list and the total count.
#[derive(Debug, Clone, PartialEq)]
pub struct EventHits {
    pub hits: Vec<SearchHit>,
    pub total: usize,
}

/// The outcome of a search across sessions.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchOutcome<S> {
    pub groups: Vec<SessionHits<S>>,
    pub scanned: usize,
    pub more: bool,
    pub cancelled: bool,
}

/// The part of an event the query matched: its words, command or a path.
pub fn matched_field(event: &TimelineEvent, query: &str) -> String {
    let wanted = needle(query);
    let fields: Vec<&str> = [
        Some(event.text.as_str()),
        event.command.as_deref(),
        event.path.as_deref(),
    ]
    .into_iter()
    .flatten()
    .chain(event.paths.iter().flatten().map(String::as_str))
    .collect();
    fields
        .into_iter()
        .find(|field| field.to_lowercase().contains(&wanted))
        .unwrap_or(&event.text)
        .to_string()
}

/// A short stretch of text around the first match, with every match marked.
pub fn snippet_parts(text: &str, query: &str, radius: usize) -> Vec<TextPart> {
    let flat_text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let total = flat_text.chars().count();
    let wanted = needle(query);
    let found = flat_text
        .to_lowercase()
        .find(&wanted)
        .filter(|_| !wanted.is_empty());
    let Some(byte_at) = found else {
        let body = if total > radius * 2 {
            format!(
                "{}…",
                flat_text.chars().take(radius * 2).collect::<String>()
            )
        } else {
            flat_text
        };
        return vec![TextPart {
            text: body,
            matched: false,
        }];
    };
    let at = flat_text
        .to_lowercase()
        .get(..byte_at)
        .map_or(0, |before| before.chars().count());
    let start = at.saturating_sub(radius);
    let end = total.min(at + wanted.chars().count() + radius);
    let window: String = flat_text.chars().skip(start).take(end - start).collect();
    let body = format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        window,
        if end < total { "…" } else { "" }
    );
    highlight_parts(&body, query)
}

/// The matches in one session's events, for the chosen filter: the first few and the total.
pub fn search_session_events(
    events: &[TimelineEvent],
    query: &str,
    filter: TimelineFilter,
) -> EventHits {
    let shown = filter_events(&merge_timeline(events, &[]), filter);
    let matches = search_events(&shown, query);
    let hits = matches
        .iter()
        .take(SEARCH_HITS_SHOWN)
        .map(|index| {
            let event = &shown[*index];
            SearchHit {
                at: event.at,
                kind: event.kind,
                text: event.text.clone(),
                snippet: snippet_parts(&matched_field(event, query), query, SNIPPET_RADIUS),
            }
        })
        .collect();
    EventHits {
        hits,
        total: matches.len(),
    }
}

/// Looks through sessions in the order given and stops at `max_groups` sessions with matches, or as soon as `is_cancelled` says so.
/// `load` returns None for a session whose events cannot be read; that session has no matches.
pub fn run_timeline_search<S: Clone>(
    sessions: &[S],
    mut load: impl FnMut(&S) -> Option<Vec<TimelineEvent>>,
    query: &str,
    filter: TimelineFilter,
    mut is_cancelled: impl FnMut() -> bool,
    max_groups: usize,
) -> SearchOutcome<S> {
    let mut groups = Vec::new();
    let mut scanned = 0;
    let done = |groups, scanned, more, cancelled| SearchOutcome {
        groups,
        scanned,
        more,
        cancelled,
    };
    if needle(query).is_empty() {
        return done(groups, scanned, false, false);
    }
    for session in sessions {
        if is_cancelled() {
            return done(groups, scanned, false, true);
        }
        if groups.len() >= max_groups {
            return done(groups, scanned, true, false);
        }
        let events = load(session);
        scanned += 1;
        if is_cancelled() {
            return done(groups, scanned, false, true);
        }
        if let Some(events) = events {
            let found = search_session_events(&events, query, filter);
            if found.total > 0 {
                groups.push(SessionHits {
                    session: session.clone(),
                    hits: found.hits,
                    total: found.total,
                });
            }
        }
    }
    done(groups, scanned, false, false)
}
