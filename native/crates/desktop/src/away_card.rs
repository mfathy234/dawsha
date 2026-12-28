//! "While you were away": what happened between leaving and coming back, the words of its card on Home and the rule for
//! Allow. Pure: the window hands it the sessions it sees and keeps the card in the settings.

use crate::home_needs::{card_ask, fits_card, quick_replies, QuickReply};
use chrono::TimeZone;
use dawsha_status::prompt::{parse_permission_detail, whole_command, CUT_COMMAND};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// The most happenings one card keeps.
const KEPT: usize = 60;
/// The longest name or place kept for one happening.
const TEXT_MAX: usize = 160;
const MINUTE: i64 = 60_000;
const NUMBERS: [&str; 9] = [
    "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine",
];

/// Which column of the card a happening stands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Needs,
    Wrong,
    Done,
}

/// Where a happening leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Session(u64),
    Run(String),
    Missions,
    Work,
    Nowhere,
}

/// How a question was answered on the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answered {
    Allowed,
    Denied,
    Chosen,
}

impl Answered {
    pub fn words(self) -> &'static str {
        match self {
            Self::Allowed => "Allowed. It is working again.",
            Self::Denied => "Denied. It will look for another way.",
            Self::Chosen => "Answered. It is working again.",
        }
    }
}

/// One thing that happened, at `at` in milliseconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub at: i64,
    pub column: Column,
    pub target: Target,
    pub name: String,
    /// Where it went wrong, such as "at the installer"; empty when there is nothing to add.
    pub detail: String,
    /// The project's folder.
    pub project: String,
    pub answered: Option<Answered>,
    /// The session moved on, so its question is gone.
    pub over: bool,
}

impl Event {
    pub fn new(at: i64, column: Column, target: Target, name: &str, project: &str) -> Self {
        Self {
            at,
            column,
            target,
            name: bounded(name),
            detail: String::new(),
            project: project.to_string(),
            answered: None,
            over: false,
        }
    }

    pub fn detail(mut self, detail: &str) -> Self {
        self.detail = bounded(detail);
        self
    }

    /// "ledger, 03:12, at the installer".
    pub fn about(&self) -> String {
        let time = chrono::Local
            .timestamp_millis_opt(self.at)
            .single()
            .map(|at| at.format("%H:%M").to_string())
            .unwrap_or_default();
        [project_name(&self.project), &time, &self.detail]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn same_thing(&self, other: &Self) -> bool {
        self.column == other.column && self.target == other.target && self.name == other.name
    }
}

fn bounded(text: &str) -> String {
    text.trim().chars().take(TEXT_MAX).collect()
}

pub fn project_name(folder: &str) -> &str {
    folder
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
}

/// Keeps the newest of two happenings that say the same thing, and no more than [`KEPT`].
pub fn keep(events: &mut Vec<Event>, event: Event) {
    events.retain(|old| !old.same_thing(&event));
    events.push(event);
    let over = events.len().saturating_sub(KEPT);
    events.drain(..over);
}

/// The card of one time away. It is kept until "Got it", which drops it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub from: i64,
    pub until: i64,
    /// How many sessions worked.
    pub worked: u32,
    pub events: Vec<Event>,
}

impl Card {
    /// Only what happened inside the time away; with nothing at all there is no card.
    pub fn build(from: i64, until: i64, worked: usize, happened: Vec<Event>) -> Option<Self> {
        let mut events = Vec::new();
        for event in happened {
            if (from..=until).contains(&event.at) {
                keep(&mut events, event);
            }
        }
        (!events.is_empty()).then(|| Self {
            from,
            until,
            worked: u32::try_from(worked).unwrap_or(u32::MAX),
            events,
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "from": self.from,
            "until": self.until,
            "worked": self.worked,
            "events": self.events.iter().map(event_value).collect::<Vec<_>>(),
        })
    }

    /// Anything unreadable is no card.
    pub fn from_value(value: &Value) -> Option<Self> {
        let events: Vec<Event> = value["events"]
            .as_array()?
            .iter()
            .take(KEPT)
            .filter_map(event_from)
            .collect();
        Some(Self {
            from: value["from"].as_i64()?,
            until: value["until"].as_i64()?,
            worked: u32::try_from(value["worked"].as_u64()?).ok()?,
            events,
        })
    }
}

fn event_value(event: &Event) -> Value {
    let (kind, session, run) = match &event.target {
        Target::Session(id) => ("session", Some(*id), None),
        Target::Run(id) => ("run", None, Some(id.as_str())),
        Target::Missions => ("missions", None, None),
        Target::Work => ("work", None, None),
        Target::Nowhere => ("none", None, None),
    };
    json!({
        "at": event.at,
        "column": match event.column {
            Column::Needs => "needs",
            Column::Wrong => "wrong",
            Column::Done => "done",
        },
        "target": kind,
        "session": session,
        "run": run,
        "name": event.name,
        "detail": event.detail,
        "project": event.project,
        "answered": event.answered.map(|answered| match answered {
            Answered::Allowed => "allowed",
            Answered::Denied => "denied",
            Answered::Chosen => "chosen",
        }),
        "over": event.over,
    })
}

fn event_from(value: &Value) -> Option<Event> {
    let column = match value["column"].as_str()? {
        "needs" => Column::Needs,
        "wrong" => Column::Wrong,
        "done" => Column::Done,
        _ => return None,
    };
    let target = match value["target"].as_str()? {
        "session" => Target::Session(value["session"].as_u64()?),
        "run" => Target::Run(value["run"].as_str()?.to_string()),
        "missions" => Target::Missions,
        "work" => Target::Work,
        _ => Target::Nowhere,
    };
    let text = |key: &str| value[key].as_str().unwrap_or_default();
    let mut event = Event::new(
        value["at"].as_i64()?,
        column,
        target,
        text("name"),
        text("project"),
    )
    .detail(text("detail"));
    event.answered = match value["answered"].as_str() {
        Some("allowed") => Some(Answered::Allowed),
        Some("denied") => Some(Answered::Denied),
        Some("chosen") => Some(Answered::Chosen),
        _ => None,
    };
    event.over = value["over"].as_bool() == Some(true);
    Some(event)
}

/// What a session is doing when it is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenState {
    Needs,
    Working,
    Idle,
    Ended(i32),
}

#[derive(Debug, Clone)]
pub struct Seen {
    pub session: u64,
    pub name: String,
    pub project: String,
    pub state: SeenState,
}

/// Follows the sessions while the person is away and keeps what changed.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    states: HashMap<u64, SeenState>,
    pub worked: HashSet<u64>,
    /// Orchestrator tasks that had failed, as run and task.
    pub failed_tasks: HashSet<(String, String)>,
    pub events: Vec<Event>,
}

impl Watch {
    /// What the sessions did when the person left: none of it is news.
    pub fn start(seen: &[Seen]) -> Self {
        Self {
            states: seen.iter().map(|one| (one.session, one.state)).collect(),
            worked: seen
                .iter()
                .filter(|one| one.state == SeenState::Working)
                .map(|one| one.session)
                .collect(),
            ..Self::default()
        }
    }

    pub fn sample(&mut self, at: i64, seen: &[Seen]) {
        for one in seen {
            let before = self.states.insert(one.session, one.state);
            self.step(at, one, before);
        }
    }

    fn step(&mut self, at: i64, one: &Seen, before: Option<SeenState>) {
        let target = Target::Session(one.session);
        if one.state == SeenState::Working {
            self.worked.insert(one.session);
            self.events
                .retain(|event| event.column == Column::Wrong || event.target != target);
            return;
        }
        if one.state != SeenState::Needs {
            self.events
                .retain(|event| event.column != Column::Needs || event.target != target);
        }
        let event = |column, name: &str| Event::new(at, column, target.clone(), name, &one.project);
        let happened = match (before, one.state) {
            (Some(SeenState::Needs), SeenState::Needs) => None,
            (_, SeenState::Needs) => Some(event(Column::Needs, &one.name)),
            (Some(SeenState::Working), SeenState::Idle | SeenState::Ended(0)) => {
                Some(event(Column::Done, &one.name))
            }
            (Some(SeenState::Ended(_)) | None, SeenState::Ended(_)) => None,
            (_, SeenState::Ended(code)) if code != 0 => Some(
                event(Column::Wrong, &format!("{} stopped", one.name))
                    .detail(&format!("exit code {code}")),
            ),
            _ => None,
        };
        if let Some(happened) = happened {
            keep(&mut self.events, happened);
        }
    }
}

/// A waiting session's question as the card shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// The command, whole, when the screen shows one that fits.
    pub command: Option<String>,
    /// The question, when there is no command to show.
    pub words: String,
    pub replies: Vec<QuickReply>,
}

/// The command stands on the card only when all of it does; [`quick_replies`] offers Allow by the same rule.
pub fn ask(tail: &str) -> Ask {
    let whole = whole_command(tail);
    let unread = whole.is_none() && parse_permission_detail(tail).tool == "Bash";
    let command = whole
        .filter(|command| fits_card(command))
        .map(|command| command.trim().to_string());
    Ask {
        command,
        words: if unread {
            CUT_COMMAND.to_string()
        } else {
            card_ask(tail)
        },
        replies: quick_replies(tail),
    }
}

/// Whether a happening in `folder` is `project`'s own: of all the person's projects, the deepest one holds it.
pub fn owned_by(projects: &[String], folder: &str, project: &str) -> bool {
    crate::agent_control::rules::project_for_folder(projects, folder) == Some(project)
}

fn counted(number: i64, one: &str) -> String {
    format!("{number} {one}{}", if number == 1 { "" } else { "s" })
}

fn away_for(ms: i64) -> String {
    let minutes = (ms / MINUTE).max(1);
    match minutes {
        0..=59 => counted(minutes, "minute"),
        60..=2879 => counted(minutes / 60, "hour"),
        _ => counted(minutes / 1440, "day"),
    }
}

/// "You were away for 6 hours. Four sessions worked, and used $18.40 at API prices."
pub fn summary(card: &Card, cost: Option<f64>) -> String {
    let mut words = format!("You were away for {}.", away_for(card.until - card.from));
    let worked = match card.worked {
        0 => None,
        1 => Some("One session worked".to_string()),
        n => Some(match NUMBERS.get(n as usize - 1) {
            Some(word) => format!("{word} sessions worked"),
            None => format!("{n} sessions worked"),
        }),
    };
    let used = cost.map(|cost| format!("used ${cost:.2} at API prices"));
    match (worked, used) {
        (Some(worked), Some(used)) => words.push_str(&format!(" {worked}, and {used}.")),
        (Some(worked), None) => words.push_str(&format!(" {worked}.")),
        (None, Some(used)) => words.push_str(&format!(" Your agents {used}.")),
        (None, None) => {}
    }
    words
}

pub fn headline(needs: usize) -> String {
    match needs {
        0 => "While you were away".to_string(),
        1 => "One thing needs you.".to_string(),
        n => match NUMBERS.get(n - 1) {
            Some(word) => format!("{word} things need you."),
            None => format!("{n} things need you."),
        },
    }
}

/// "waits 2 h 10 min".
pub fn waits(ms: i64) -> String {
    let minutes = (ms / MINUTE).max(1);
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("waits {m} min"),
        (h, 0) => format!("waits {h} h"),
        (h, m) => format!("waits {h} h {m} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(command: &str) -> String {
        let (rule, dashes) = ("─".repeat(40), "╌".repeat(40));
        format!("{rule}\n Bash command\n Install it\n{dashes}\n{command}\n{dashes}\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No")
    }

    #[test]
    fn allow_is_offered_only_when_the_whole_command_shows() {
        let short = ask(&prompt("npm install --save-dev jsdom"));
        assert_eq!(
            short.command.as_deref(),
            Some("npm install --save-dev jsdom")
        );
        assert_eq!(short.replies, [QuickReply::Allow, QuickReply::Deny]);
        let long = ask(&prompt(&format!("echo {}", "a".repeat(400))));
        assert_eq!(long.command, None);
        assert_eq!(long.replies, [QuickReply::Deny]);
    }

    #[test]
    fn a_codex_command_is_allowed_only_when_one_whole_line_shows() {
        let codex = |command: &str| {
            format!("Would you like to run the following command?\n\n  Reason: tidy\n\n  $ {command}\n\n\u{203a} 1. Yes, proceed (y)\n  2. Yes, and don't ask again for commands that start with `echo` (p)\n  3. No, and tell Codex what to do differently (esc)")
        };
        let whole = ask(&codex("npm run migrate -- --env dev"));
        assert_eq!(
            whole.command.as_deref(),
            Some("npm run migrate -- --env dev")
        );
        assert_eq!(whole.replies, [QuickReply::Allow, QuickReply::Deny]);
        for hidden in ["echo ready\n  rm -rf build", "echo ready \u{2026}"] {
            let shown = ask(&codex(hidden));
            assert_eq!(shown.command, None, "{hidden}");
            assert_eq!(shown.replies, [QuickReply::Deny], "{hidden}");
        }
    }

    #[test]
    fn a_project_does_not_get_what_happened_in_a_project_inside_it() {
        let projects = ["C:/work/shop".to_string(), "C:/work/shop/api".to_string()];
        assert!(owned_by(&projects, "C:/work/shop/web", &projects[0]));
        assert!(!owned_by(&projects, "C:/work/shop/api", &projects[0]));
        assert!(owned_by(&projects, "C:/work/shop/api", &projects[1]));
    }

    #[test]
    fn only_what_happened_while_away_reaches_the_card() {
        let seen = |session, state| Seen {
            session,
            name: format!("s{session}"),
            project: "C:/work/demo".into(),
            state,
        };
        let mut watch = Watch::start(&[seen(1, SeenState::Needs), seen(2, SeenState::Working)]);
        watch.sample(
            2_000,
            &[seen(1, SeenState::Needs), seen(2, SeenState::Idle)],
        );
        let early = Event::new(500, Column::Done, Target::Work, "before", "");
        let late = Event::new(9_000, Column::Wrong, Target::Work, "after", "");
        let mut happened = watch.events.clone();
        happened.extend([early, late]);
        let card = Card::build(1_000, 3_000, watch.worked.len(), happened).unwrap();
        let names: Vec<_> = card.events.iter().map(|event| &event.name).collect();
        assert_eq!(names, ["s2"]);
        assert_eq!(Card::from_value(&card.to_value()), Some(card));
        let outside = Event::new(500, Column::Done, Target::Work, "before", "");
        assert_eq!(Card::build(1_000, 3_000, 4, vec![outside]), None);
    }
}
