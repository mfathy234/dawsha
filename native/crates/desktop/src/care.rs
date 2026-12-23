//! What the owner and Dawsha remember about one session besides its terminal: a note, a snooze and a when-done rule,
//! with the pure rules that run them.

pub use crate::when_done::{
    failure_message, rule_footer, step_rule, Phase, RuleAction, RuleEvent, RuleMemory,
    COMMIT_MESSAGE,
};
use chrono::{Local, NaiveTime, TimeZone};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// The longest note.
pub const NOTE_MAX: usize = 200;
/// The most times a failure may go back to the agent.
pub const RULE_TRIES_MAX: u32 = 10;
/// The tries a new rule starts with.
pub const RULE_TRIES_DEFAULT: u32 = 3;
const RULE_COMMANDS_MAX: usize = 8;
const HOUR_MS: i64 = 3_600_000;
const TOMORROW_HOUR: u32 = 9;

/// The owner's own next step for a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    /// When it was written, in Unix milliseconds.
    pub at: i64,
}

/// What ends a snooze, besides the session needing the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnoozeKind {
    Time,
    Checks,
    Needs,
}

/// A session put out of sight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snooze {
    pub kind: SnoozeKind,
    /// When a timed snooze ends, in Unix milliseconds.
    pub until: Option<i64>,
    /// How it reads in the sidebar.
    pub label: String,
}

/// The choices of the Snooze dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnoozeChoice {
    Hour,
    Tomorrow,
    Checks,
    Needs,
}

impl SnoozeChoice {
    /// The words on the choice.
    pub fn label(self) -> &'static str {
        match self {
            Self::Hour => "1 hour",
            Self::Tomorrow => "Tomorrow 9:00",
            Self::Checks => "Until its PR checks finish",
            Self::Needs => "Until it needs me",
        }
    }

    /// The snooze this choice starts at `now`.
    pub fn snooze(self, now: i64) -> Snooze {
        let (kind, until) = match self {
            Self::Hour => (SnoozeKind::Time, Some(now.saturating_add(HOUR_MS))),
            Self::Tomorrow => (SnoozeKind::Time, Some(tomorrow_morning(now))),
            Self::Checks => (SnoozeKind::Checks, None),
            Self::Needs => (SnoozeKind::Needs, None),
        };
        Snooze {
            kind,
            until,
            label: self.label().into(),
        }
    }
}

/// What happens after the checks pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RulePass {
    #[default]
    Nothing,
    Commit,
    Notify,
}

impl RulePass {
    /// The saved word.
    pub fn id(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Commit => "commit",
            Self::Notify => "notify",
        }
    }

    /// The choice saved as `id`; anything else does nothing.
    pub fn from_id(id: &str) -> Self {
        match id {
            "commit" => Self::Commit,
            "notify" => Self::Notify,
            _ => Self::Nothing,
        }
    }
}

/// "When done, run these": the project's commands after each finished turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoneRule {
    pub command_ids: Vec<String>,
    /// How many times a failure may go back to the agent in a row.
    pub tries: u32,
    pub on_pass: RulePass,
}

/// Everything remembered about one session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionCare {
    pub note: Option<Note>,
    pub snooze: Option<Snooze>,
    pub rule: Option<DoneRule>,
}

impl SessionCare {
    /// True when there is nothing to keep.
    pub fn is_empty(&self) -> bool {
        self.note.is_none() && self.snooze.is_none() && self.rule.is_none()
    }
}

/// A note from typed text; None when nothing is left of it.
pub fn note_from(text: &str, at: i64) -> Option<Note> {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = flat.chars().take(NOTE_MAX).collect();
    (!text.is_empty()).then_some(Note { text, at })
}

/// Nine in the morning on the next calendar day, in the local zone.
pub fn tomorrow_morning(now: i64) -> i64 {
    let day = Local
        .timestamp_millis_opt(now)
        .earliest()
        .and_then(|at| at.date_naive().succ_opt());
    let at = day
        .zip(NaiveTime::from_hms_opt(TOMORROW_HOUR, 0, 0))
        .and_then(|(day, time)| Local.from_local_datetime(&day.and_time(time)).earliest());
    at.map_or_else(
        || now.saturating_add(24 * HOUR_MS),
        |at| at.timestamp_millis(),
    )
}

/// "today 18:40", "yesterday 18:40" or "3 days ago".
pub fn note_stamp(note: &Note, now: i64) -> String {
    let local = |ms| Local.timestamp_millis_opt(ms).earliest();
    let (Some(at), Some(today)) = (local(note.at), local(now)) else {
        return "earlier".into();
    };
    let time = at.format("%H:%M");
    match (today.date_naive() - at.date_naive()).num_days() {
        ..=0 => format!("today {time}"),
        1 => format!("yesterday {time}"),
        days => format!("{days} days ago"),
    }
}

/// Whether a snooze ends now. `needs` is the session asking for the owner; `checks_pending` is None when no pull
/// request is known.
pub fn should_wake(snooze: &Snooze, now: i64, needs: bool, checks_pending: Option<bool>) -> bool {
    if needs {
        return true;
    }
    match snooze.kind {
        SnoozeKind::Time => snooze.until.is_some_and(|until| now >= until),
        SnoozeKind::Checks => checks_pending == Some(false),
        SnoozeKind::Needs => false,
    }
}

/// Reads the saved care, keeping only well-formed parts.
pub fn parse(raw: &Map<String, Value>) -> BTreeMap<String, SessionCare> {
    raw.iter()
        .filter_map(|(key, value)| {
            let care = SessionCare {
                note: parse_note(&value["note"]),
                snooze: parse_snooze(&value["snooze"]),
                rule: parse_rule(&value["rule"]),
            };
            (!care.is_empty()).then(|| (key.clone(), care))
        })
        .collect()
}

fn parse_note(value: &Value) -> Option<Note> {
    note_from(value["text"].as_str()?, value["at"].as_i64().unwrap_or(0))
}

fn parse_snooze(value: &Value) -> Option<Snooze> {
    let kind = match value["kind"].as_str()? {
        "time" => SnoozeKind::Time,
        "checks" => SnoozeKind::Checks,
        "needs" => SnoozeKind::Needs,
        _ => return None,
    };
    let until = value["until"].as_i64().filter(|_| kind == SnoozeKind::Time);
    if kind == SnoozeKind::Time && until.is_none() {
        return None;
    }
    let label = value["label"].as_str().unwrap_or_default();
    Some(Snooze {
        kind,
        until,
        label: label.chars().take(60).collect(),
    })
}

fn parse_rule(value: &Value) -> Option<DoneRule> {
    let mut command_ids: Vec<String> = Vec::new();
    for id in value["commandIds"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
    {
        let fine = !id.is_empty() && id.len() <= 512 && !id.contains('\0');
        if fine && command_ids.len() < RULE_COMMANDS_MAX && !command_ids.iter().any(|c| c == id) {
            command_ids.push(id.to_string());
        }
    }
    if command_ids.is_empty() {
        return None;
    }
    let tries = value["tries"].as_u64().map_or(RULE_TRIES_DEFAULT, |tries| {
        u32::try_from(tries).map_or(RULE_TRIES_MAX, |tries| tries.min(RULE_TRIES_MAX))
    });
    Some(DoneRule {
        command_ids,
        tries,
        on_pass: RulePass::from_id(value["onPass"].as_str().unwrap_or_default()),
    })
}

/// The care in the shape the settings file keeps it.
pub fn to_json(all: &BTreeMap<String, SessionCare>) -> Value {
    let entries = all.iter().map(|(key, care)| {
        let mut object = Map::new();
        if let Some(note) = &care.note {
            object.insert("note".into(), json!({ "text": note.text, "at": note.at }));
        }
        if let Some(snooze) = &care.snooze {
            let kind = match snooze.kind {
                SnoozeKind::Time => "time",
                SnoozeKind::Checks => "checks",
                SnoozeKind::Needs => "needs",
            };
            let value = json!({ "kind": kind, "until": snooze.until, "label": snooze.label });
            object.insert("snooze".into(), value);
        }
        if let Some(rule) = &care.rule {
            let value = json!({
                "commandIds": rule.command_ids,
                "tries": rule.tries,
                "onPass": rule.on_pass.id(),
            });
            object.insert("rule".into(), value);
        }
        (key.clone(), Value::Object(object))
    });
    Value::Object(entries.collect())
}
