//! The words and order of the sidebar, as Dawsha 1 has them: state words, project marks,
//! times, sorting, filtering and the groups.

use super::project::{Project, Sort};

/// What a session is doing, most urgent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Waiting for the user.
    Needs,
    /// Finished and not looked at yet.
    Done,
    /// Busy.
    Working,
    /// Doing nothing.
    Idle,
    /// The program ended.
    Exited,
}

impl State {
    /// The word on the row.
    pub fn label(self) -> &'static str {
        match self {
            State::Needs => "Needs you",
            State::Done => "Done",
            State::Working => "Working",
            State::Idle => "Idle",
            State::Exited => "Exited",
        }
    }
}

/// "Working · 2 agents", "Idle", "Needs you".
pub fn status_line(state: State, agents: usize) -> String {
    if state == State::Working && agents > 0 {
        let plural = if agents == 1 { "" } else { "s" };
        format!("{} · {agents} agent{plural}", state.label())
    } else {
        state.label().to_string()
    }
}

/// How long a session has been in its state; empty under ten seconds, then steps of ten seconds,
/// minutes, hours and days.
pub fn span_short(secs: u64) -> String {
    match secs {
        0..=9 => String::new(),
        10..=59 => format!("{}s", secs / 10 * 10),
        60..=3599 => format!("{}m", secs / 60),
        3600..=172_799 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

/// The time on a row's right: nothing for an idle or ended session.
pub fn session_time(state: State, secs: u64) -> String {
    match state {
        State::Idle | State::Exited => String::new(),
        _ => span_short(secs),
    }
}

/// What a project's row says at its right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectState {
    /// "2 need you".
    Needs(String),
    /// "working".
    Working,
    /// The number of open sessions.
    Count(usize),
}

/// The word or number for a project whose sessions are in `states`.
pub fn project_state(states: &[State]) -> Option<ProjectState> {
    let needs = states.iter().filter(|&&s| s == State::Needs).count();
    if needs > 0 {
        let verb = if needs == 1 { "needs" } else { "need" };
        return Some(ProjectState::Needs(format!("{needs} {verb} you")));
    }
    if states.contains(&State::Working) {
        return Some(ProjectState::Working);
    }
    let open = states.iter().filter(|&&s| s != State::Exited).count();
    (open > 0).then_some(ProjectState::Count(open))
}

/// One or two letters: the initials of the first two words, or a single word's first two letters.
/// A capital after a small letter or a digit starts a word too.
pub fn monogram(name: &str) -> String {
    let mut words = words(name).into_iter();
    let first = words.next().unwrap_or_else(|| "?".into());
    let letters: String = match words.next() {
        Some(second) => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect(),
        None => first.chars().take(2).collect(),
    };
    letters.to_uppercase()
}

fn words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut letters = name.chars().peekable();
    let mut before = None;
    while let Some(c) = letters.next() {
        let gap = c.is_whitespace() || matches!(c, '-' | '_' | '.');
        let camel = c.is_uppercase()
            && before.is_some_and(|b: char| {
                b.is_lowercase()
                    || b.is_numeric()
                    // The last capital of a run starts the next word, as in "HRPortal".
                    || (b.is_uppercase() && letters.peek().is_some_and(|n| n.is_lowercase()))
            });
        if (gap || camel) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if !gap {
            word.push(c);
        }
        before = Some(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// The project colours, as `0xrrggbb`; white letters are readable on each.
pub const PROJECT_COLORS: [u32; 8] = [
    0x3f6fb5, 0x3e7d4f, 0xa8563a, 0x82529a, 0x2c7a78, 0x8a6418, 0x55677f, 0xa34a66,
];

/// The colours saved by older versions; each stands for the one at its place in [`PROJECT_COLORS`].
const OLD_COLORS: [u32; 8] = [
    0x7c9cd6, 0x8fb38a, 0xc58a6b, 0xb48ac0, 0x6fb3b0, 0xc9a66b, 0x8a9bb0, 0xc07f8f,
];

/// The owner's colour, or the one the name hashes to (the same name gives the same colour).
pub fn project_color(name: &str, picked: Option<&str>) -> u32 {
    let picked = picked
        .and_then(|c| c.strip_prefix('#'))
        .and_then(|c| u32::from_str_radix(c, 16).ok())
        .and_then(|color| {
            let at = |list: &[u32; 8]| list.iter().position(|&c| c == color);
            at(&PROJECT_COLORS)
                .or_else(|| at(&OLD_COLORS))
                .map(|at| PROJECT_COLORS[at])
        });
    picked.unwrap_or_else(|| {
        let hash = name
            .trim()
            .to_lowercase()
            .chars()
            .fold(5381u32, |value, c| {
                value.wrapping_mul(33).wrapping_add(u32::from(c))
            });
        let at = usize::try_from(hash % 8).unwrap_or_default();
        PROJECT_COLORS[at]
    })
}

/// One open session, as the sidebar lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// The pane's place in the window's list.
    pub pane: usize,
    /// The supervisor's session number.
    pub id: u64,
    /// The name shown.
    pub title: String,
    /// The id of the project it belongs to.
    pub project: String,
    /// What it is doing.
    pub state: State,
    /// Seconds in that state.
    pub secs: u64,
    /// When it last started or changed, in Unix seconds.
    pub at: u64,
}

/// A project with the sessions listed under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The project.
    pub project: Project,
    /// Indices into the session list.
    pub sessions: Vec<usize>,
}

/// The projects in the sidebar's zones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Zones {
    /// Projects with sessions, or every match while filtering.
    pub active: Vec<Entry>,
    /// Pinned projects without sessions.
    pub pinned: Vec<Entry>,
    /// The rest, under "No sessions".
    pub quiet: Vec<Entry>,
    /// How many projects are hidden for having no session.
    pub hidden: usize,
}

/// Pinned first; then the chosen order, ties keeping the stored order.
pub fn sort_projects(projects: &[Project], sort: Sort, sessions: &[Session]) -> Vec<Project> {
    let mut sorted = projects.to_vec();
    let activity = |p: &Project| {
        sessions
            .iter()
            .filter(|s| s.project == p.id)
            .map(|s| s.at / 300)
            .max()
            .unwrap_or(0)
    };
    match sort {
        Sort::Manual => {}
        Sort::Name => sorted.sort_by_cached_key(|p| p.name.to_lowercase()),
        Sort::Recent => sorted.sort_by_cached_key(|p| std::cmp::Reverse(activity(p))),
    }
    sorted.sort_by_key(|p| !p.pinned);
    sorted
}

/// Splits the sorted projects into zones. A filter keeps matching projects with all their
/// sessions, and other projects with only their matching sessions.
pub fn zones(sorted: &[Project], sessions: &[Session], filter: &str, hide_empty: bool) -> Zones {
    let needle = filter.trim().to_lowercase();
    let mut zones = Zones::default();
    for project in sorted {
        let named = project.name.to_lowercase().contains(&needle);
        let own: Vec<usize> = sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| s.project == project.id)
            .filter(|(_, s)| named || s.title.to_lowercase().contains(&needle))
            .map(|(at, _)| at)
            .collect();
        let entry = Entry {
            project: project.clone(),
            sessions: own,
        };
        if !needle.is_empty() {
            if named || !entry.sessions.is_empty() {
                zones.active.push(entry);
            }
        } else if !entry.sessions.is_empty() {
            zones.active.push(entry);
        } else if hide_empty {
            zones.hidden += 1;
        } else if project.pinned {
            zones.pinned.push(entry);
        } else {
            zones.quiet.push(entry);
        }
    }
    zones
}
