//! What a recap tells: each session once, what was merged and finished, and who still waits.

use crate::pip_life::{minutes_text, NoteSession, PipEvent};
use crate::ui::joined;
use std::time::Duration;

/// The most sessions one recap names.
const SESSIONS_MAX: usize = 4;
/// A wait shorter than this is not worth telling.
const MIN_WAIT: Duration = Duration::from_secs(60);

/// A session that still needs the person: its id, its name and for how long.
pub type Waiting = (u64, String, Duration);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Recap {
    pub sessions: Vec<NoteSession>,
    pub lines: Vec<String>,
}

impl Recap {
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty() && self.lines.is_empty()
    }
}

/// Tells `events`, the oldest first. The sessions that wait come first, then the ones that finished last.
pub fn recap<'a>(events: impl Iterator<Item = &'a PipEvent>, waiting: &[Waiting]) -> Recap {
    let mut finished: Vec<(u64, String, usize)> = Vec::new();
    let mut merged: Vec<u64> = Vec::new();
    let mut unnamed = 0usize;
    let mut told: Vec<String> = Vec::new();
    for event in events {
        match event {
            PipEvent::Finished { session, name } => {
                let before = finished.iter().position(|(id, ..)| id == session);
                let replies = before.map_or(0, |at| finished.remove(at).2) + 1;
                finished.push((*session, name.clone(), replies));
            }
            PipEvent::Merged { number: Some(n) } if !merged.contains(n) => merged.push(*n),
            PipEvent::Merged { number: Some(_) } => {}
            PipEvent::Merged { number: None } => unnamed += 1,
            PipEvent::Mission { name } => {
                add(&mut told, format!("Mission {} finished", joined(name)))
            }
            PipEvent::Handover { name, to } => {
                add(&mut told, format!("{} handed over to {to}", joined(name)));
            }
            PipEvent::TestsPassed => add(&mut told, "Tests passed".to_string()),
            PipEvent::ListDone { .. } | PipEvent::LongRun { .. } => {}
        }
    }
    let mut waits: Vec<&Waiting> = waiting.iter().filter(|wait| wait.2 >= MIN_WAIT).collect();
    waits.sort_by_key(|wait| std::cmp::Reverse(wait.2));
    let row = |session: u64, name: &str, about: String| NoteSession {
        session,
        name: name.to_string(),
        about,
    };
    let mut sessions: Vec<NoteSession> = waits
        .iter()
        .map(|(id, name, time)| row(*id, name, format!("waits {}", minutes_text(*time))))
        .collect();
    finished.retain(|(id, ..)| !waits.iter().any(|wait| wait.0 == *id));
    sessions.extend(finished.iter().rev().map(|(id, name, replies)| {
        let word = if *replies == 1 { "reply" } else { "replies" };
        row(*id, name, format!("{replies} {word}"))
    }));
    let more = sessions.len().saturating_sub(SESSIONS_MAX);
    sessions.truncate(SESSIONS_MAX);

    let mut lines = Vec::new();
    match more {
        0 => {}
        1 => lines.push("and 1 more session".to_string()),
        _ => lines.push(format!("and {more} more sessions")),
    }
    lines.extend(merged_line(&merged, unnamed));
    lines.extend(told);
    Recap { sessions, lines }
}

fn add(told: &mut Vec<String>, line: String) {
    if !told.contains(&line) {
        told.push(line);
    }
}

/// "PR #7 merged", "PRs #7, #8 and #9 merged".
fn merged_line(numbers: &[u64], unnamed: usize) -> Option<String> {
    let names: Vec<String> = numbers.iter().map(|n| format!("#{n}")).collect();
    match (names.as_slice(), unnamed) {
        ([], 0) => None,
        ([], 1) => Some("1 pull request merged".to_string()),
        ([one], 0) => Some(format!("PR {one} merged")),
        ([before @ .., last], 0) if before.len() < 4 => {
            Some(format!("PRs {} and {last} merged", before.join(", ")))
        }
        (some, unnamed) => Some(format!("{} pull requests merged", some.len() + unnamed)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_with_many_replies_is_told_once() {
        let done = |session: u64, name: &str| PipEvent::Finished {
            session,
            name: name.to_string(),
        };
        let mut events = vec![done(1, "Chat"), done(2, "Game"), done(1, "Chat, renamed")];
        events.extend([79, 82, 82].map(|n| PipEvent::Merged { number: Some(n) }));
        events.extend([PipEvent::TestsPassed, PipEvent::TestsPassed]);
        let waits = [(3, "Site".to_string(), Duration::from_secs(720))];
        let told = recap(events.iter(), &waits);
        let rows: Vec<_> = told
            .sessions
            .iter()
            .map(|row| (row.name.as_str(), row.about.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Site", "waits 12 min"),
                ("Chat, renamed", "2 replies"),
                ("Game", "1 reply")
            ]
        );
        assert_eq!(told.lines, ["PRs #79 and #82 merged", "Tests passed"]);

        let many: Vec<_> = (1..=6).map(|id| done(id, "S")).collect();
        let told = recap(many.iter(), &[]);
        assert_eq!((told.sessions.len(), told.sessions[0].session), (4, 6));
        assert_eq!(told.lines, ["and 2 more sessions"]);
    }
}
