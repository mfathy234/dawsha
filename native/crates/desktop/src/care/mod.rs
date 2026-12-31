//! What the window remembers about a session and a project besides the terminal: the given name,
//! the tag, the pin, a note, a snooze and spending limits. The rules are Dawsha 1's.

mod auto_tag;
pub use auto_tag::auto_tag;
pub mod store;

use chrono::{Datelike, Local, TimeZone, Timelike};

pub use store::{Kept, Store};

/// The longest name a session may be given, in characters.
pub const NAME_MAX: usize = 160;
/// The longest note, in characters.
pub const NOTE_MAX: usize = 200;
const HOUR_MS: i64 = 3_600_000;
const TOMORROW_HOUR: u32 = 9;

fn one_line(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A typed session name: one line, at most [`NAME_MAX`] characters, None when nothing is left.
pub fn clean_name(raw: &str) -> Option<String> {
    let name: String = one_line(raw).chars().take(NAME_MAX).collect();
    let name = name.trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// The kind of work a session does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Bug,
    Feature,
    Review,
    Research,
    Docs,
}

impl Tag {
    /// Every tag in menu order.
    pub const ALL: [Tag; 5] = [
        Tag::Bug,
        Tag::Feature,
        Tag::Review,
        Tag::Research,
        Tag::Docs,
    ];

    /// The saved word.
    pub fn id(self) -> &'static str {
        match self {
            Tag::Bug => "bug",
            Tag::Feature => "feature",
            Tag::Review => "review",
            Tag::Research => "research",
            Tag::Docs => "docs",
        }
    }

    /// The word in the menu.
    pub fn label(self) -> &'static str {
        match self {
            Tag::Bug => "Bug",
            Tag::Feature => "Feature",
            Tag::Review => "Review",
            Tag::Research => "Research",
            Tag::Docs => "Docs",
        }
    }

    /// The tag saved as `id`.
    pub fn from_id(id: &str) -> Option<Tag> {
        Tag::ALL.into_iter().find(|tag| tag.id() == id)
    }
}

/// The owner's next step for a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    /// When it was written, Unix milliseconds.
    pub at: i64,
}

/// What brings a snoozed session back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnoozeKind {
    Time,
    Checks,
    Needs,
}

/// A session put out of sight for a while.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snooze {
    pub kind: SnoozeKind,
    /// When a timed snooze ends, Unix milliseconds.
    pub until: Option<i64>,
    /// How it reads in the sidebar, such as "1 hour".
    pub label: String,
}

/// The ways to snooze, as the dialog offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnoozeChoice {
    Hour,
    Tomorrow,
    Checks,
    Needs,
}

impl SnoozeChoice {
    /// The words of the choice.
    pub fn label(self) -> &'static str {
        match self {
            SnoozeChoice::Hour => "1 hour",
            SnoozeChoice::Tomorrow => "Tomorrow 9:00",
            SnoozeChoice::Checks => "Until its PR checks finish",
            SnoozeChoice::Needs => "Until it needs me",
        }
    }
}

/// Nine in the morning on the next calendar day, in the local zone.
pub fn tomorrow_morning(now: i64) -> i64 {
    let next = Local
        .timestamp_millis_opt(now)
        .single()
        .and_then(|at| at.date_naive().succ_opt())
        .and_then(|day| day.and_hms_opt(TOMORROW_HOUR, 0, 0))
        .and_then(|at| Local.from_local_datetime(&at).earliest());
    next.map_or(now + 24 * HOUR_MS, |at| at.timestamp_millis())
}

/// The snooze a choice makes at `now`.
pub fn snooze_for(choice: SnoozeChoice, now: i64) -> Snooze {
    let (kind, until) = match choice {
        SnoozeChoice::Hour => (SnoozeKind::Time, Some(now + HOUR_MS)),
        SnoozeChoice::Tomorrow => (SnoozeKind::Time, Some(tomorrow_morning(now))),
        SnoozeChoice::Checks => (SnoozeKind::Checks, None),
        SnoozeChoice::Needs => (SnoozeKind::Needs, None),
    };
    Snooze {
        kind,
        until,
        label: choice.label().to_string(),
    }
}

/// Whether a snooze ends now. A session that needs the owner always comes back; `checks_pending`
/// is None when no pull request is known.
pub fn should_wake(snooze: &Snooze, now: i64, needs: bool, checks_pending: Option<bool>) -> bool {
    needs
        || match snooze.kind {
            SnoozeKind::Time => snooze.until.is_some_and(|until| now >= until),
            SnoozeKind::Checks => checks_pending != Some(true),
            SnoozeKind::Needs => false,
        }
}

/// "today 18:40", "yesterday 09:05" or "3 days ago" for a note.
pub fn note_stamp(at: i64, now: i64) -> String {
    let local = |ms: i64| Local.timestamp_millis_opt(ms).single();
    let (Some(then), Some(today)) = (local(at), local(now)) else {
        return String::new();
    };
    let days = today.date_naive().num_days_from_ce() - then.date_naive().num_days_from_ce();
    let time = format!("{:02}:{:02}", then.hour(), then.minute());
    match days {
        i32::MIN..=0 => format!("today {time}"),
        1 => format!("yesterday {time}"),
        _ => format!("{days} days ago"),
    }
}

/// What is remembered about one open session.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mine {
    /// The pane's own text size; None follows the setting.
    pub zoom: Option<u8>,
    /// The name the owner gave, shown instead of the agent's.
    pub name: Option<String>,
    pub tag: Option<Tag>,
    /// Pinned to the top of the sidebar.
    pub starred: bool,
    /// Kept out of Finished until the owner lets it tidy itself.
    pub keep_here: bool,
    /// Kept on screen beside a maximised pane.
    pub pinned: bool,
    pub note: Option<Note>,
    pub snooze: Option<Snooze>,
    /// What runs when a turn finishes.
    pub rule: Option<crate::when_done::DoneRule>,
    /// The tab its panel was left on.
    pub side: Option<crate::sessions_prefs::SideTab>,
}
