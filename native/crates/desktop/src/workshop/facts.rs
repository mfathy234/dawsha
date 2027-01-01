//! Who works in which room: the agent sessions that are open now, two to a room, by project.

use super::sign::Sign;
use crate::frame::model::State;
use crate::pane::Kind;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Desks in one room.
pub const DESKS: usize = 2;
/// The most rooms the building gets.
pub const ROOMS: usize = 8;

fn capital(word: &str) -> String {
    let mut chars = word.chars();
    let first = chars.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}

/// A model as people say it: "claude-opus-5-6[1m]" is "Opus 5.6". A name that is already readable stays as it is.
pub fn readable_model(model: Option<&str>) -> Option<String> {
    let model = model.map(str::trim).filter(|model| !model.is_empty())?;
    let id = model.split('[').next().unwrap_or(model);
    if let Some(rest) = id.strip_prefix("claude-") {
        let is_number = |part: &&str| part.bytes().all(|b| b.is_ascii_digit());
        let family = rest.split('-').find(|part| !is_number(part))?;
        // A long number is the day the model came out.
        let version: Vec<&str> = rest
            .split('-')
            .filter(|part| is_number(part) && part.len() < 3)
            .collect();
        let name = format!("{} {}", capital(family), version.join("."));
        return Some(name.trim_end().to_string());
    }
    if let Some(rest) = id.strip_prefix("gpt-") {
        let words: Vec<String> = rest.split('-').map(capital).collect();
        return Some(format!("GPT-{}", words.join(" ")));
    }
    Some(model.to_string())
}

/// Somebody in the building: a session, or one of the helpers that work for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Who {
    pub session: u64,
    pub helper: Option<u64>,
}

impl Who {
    pub fn lead(session: u64) -> Self {
        Self {
            session,
            helper: None,
        }
    }
}

/// A helper at work for a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helper {
    /// Its id in short, the same as long as it works.
    pub key: u64,
    pub name: String,
    pub model: Option<String>,
    pub kind: Kind,
    /// The last things it did, the newest at the end.
    pub recent: Vec<String>,
}

pub fn key_of(id: &str) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

/// One agent session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worker {
    /// The supervisor's session number.
    pub id: u64,
    pub name: String,
    pub model: Option<String>,
    pub kind: Kind,
    pub state: State,
    /// Waits for its usage limit to end.
    pub limited: bool,
    /// The steps of its to-do list.
    pub done: usize,
    pub total: usize,
    /// Notes it added since Dawsha was opened.
    pub notes: usize,
    /// Whether the person is busy with it: its terminal is open here, or words they typed wait in it.
    pub kept: bool,
    /// Helpers at work for it now, who share its room.
    pub helpers: Vec<Helper>,
}

impl Worker {
    /// Whether it has nothing to do.
    pub fn rests(&self) -> bool {
        matches!(self.state, State::Idle | State::Done)
    }

    /// How many work for it, in words.
    pub fn team(&self) -> Option<String> {
        match self.helpers.len() {
            0 => None,
            1 => Some("1 helper".to_string()),
            n => Some(format!("{n} helpers")),
        }
    }

    /// The words over its head, when it has something to say.
    pub fn tag(&self) -> Option<&'static str> {
        match self.state {
            _ if self.limited => Some("At its limit"),
            State::Needs => Some("Needs you"),
            State::Done => Some("Finished"),
            _ => None,
        }
    }
}

/// One room: a project and up to [`DESKS`] of its sessions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Room {
    pub name: String,
    pub color: u32,
    /// The project's icon, which hangs in the room as a company's sign does.
    pub sign: Arc<Sign>,
    pub desks: Vec<Worker>,
}

/// Puts each project's workers in rooms of its own. The second value is how many found no desk.
pub fn rooms(projects: Vec<Room>) -> (Vec<Room>, usize) {
    let all: Vec<Room> = projects
        .into_iter()
        .flat_map(|project| {
            let Room {
                name,
                color,
                sign,
                desks,
            } = project;
            desks
                .chunks(DESKS)
                .map(|desks| Room {
                    name: name.clone(),
                    color,
                    sign: Arc::clone(&sign),
                    desks: desks.to_vec(),
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let left = all.iter().skip(ROOMS).map(|room| room.desks.len()).sum();
    (all.into_iter().take(ROOMS).collect(), left)
}

/// "1 needs you, 2 working, 1 finished": the line beside the title. The first value is the part that needs the person.
pub fn summary(rooms: &[Room], left: usize) -> (Option<String>, String) {
    let of = |wanted: State| {
        let workers = rooms.iter().flat_map(|room| &room.desks);
        workers.filter(|w| !w.limited && w.state == wanted).count()
    };
    let limited = rooms.iter().flat_map(|room| &room.desks);
    let limited = limited.filter(|w| w.limited).count();
    let needs = match of(State::Needs) {
        0 => None,
        1 => Some("1 needs you".to_string()),
        n => Some(format!("{n} need you")),
    };
    let rest = [
        (of(State::Working), "working"),
        (of(State::Done), "finished"),
        (of(State::Idle), "resting"),
        (limited, "at a limit"),
        (left, "with no room left"),
    ];
    let rest: Vec<String> = rest
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, word)| format!("{n} {word}"))
        .collect();
    (needs, rest.join(", "))
}

#[cfg(test)]
mod model_tests {
    use super::*;

    #[test]
    fn raw_model_ids_are_readable_and_named_models_stay_as_written() {
        let pairs = [
            ("claude-haiku-5-5", "Haiku 5.5"),
            ("claude-opus-5-6[1m]", "Opus 5.6"),
            ("claude-opus-5-20260401", "Opus 5"),
            ("claude-3-5-sonnet-20241022", "Sonnet 3.5"),
            ("gpt-6-luna", "GPT-6 Luna"),
            ("Opus 5.6", "Opus 5.6"),
        ];
        for (id, name) in pairs {
            assert_eq!(readable_model(Some(id)).as_deref(), Some(name));
        }
        assert_eq!(readable_model(Some(" ")), None);
    }
}
