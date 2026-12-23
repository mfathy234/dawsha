//! How Pip looks and behaves, kept under `companion` with the Electron app's names. Pure.

use crate::companion::Mood;
use serde_json::{Map, Value};

/// The five coats Pip can wear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Coat {
    #[default]
    Mint,
    Sky,
    Peach,
    Lilac,
    Graphite,
}

/// What Pip wears on top of the coat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Accessory {
    #[default]
    None,
    Bow,
    Cap,
    Glasses,
    Scarf,
    Headphones,
    PartyHat,
}

/// How large Pip floats over the terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PipSize {
    Small,
    #[default]
    Medium,
    Large,
}

macro_rules! saved_names {
    ($type:ty, $(($value:ident, $id:literal, $label:literal)),+) => {
        impl $type {
            pub const ALL: &'static [Self] = &[$(Self::$value),+];

            pub fn id(self) -> &'static str {
                match self {
                    $(Self::$value => $id),+
                }
            }

            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$value => $label),+
                }
            }

            fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|item| item.id() == id)
            }
        }
    };
}

saved_names!(
    Coat,
    (Mint, "mint", "Mint"),
    (Sky, "sky", "Sky"),
    (Peach, "peach", "Peach"),
    (Lilac, "lilac", "Lilac"),
    (Graphite, "graphite", "Graphite")
);
saved_names!(
    Accessory,
    (None, "none", "None"),
    (Bow, "bow", "Bow"),
    (Cap, "cap", "Cap"),
    (Glasses, "glasses", "Glasses"),
    (Scarf, "scarf", "Scarf"),
    (Headphones, "headphones", "Headphones"),
    (PartyHat, "party-hat", "Party hat")
);
saved_names!(
    PipSize,
    (Small, "small", "Small"),
    (Medium, "medium", "Medium"),
    (Large, "large", "Large")
);

impl PipSize {
    pub fn pixels(self) -> f32 {
        match self {
            Self::Small => 48.0,
            Self::Medium => 64.0,
            Self::Large => 88.0,
        }
    }
}

/// One choice made in "Customize Pip".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipChange {
    Coat(Coat),
    MatchAccent(bool),
    Accessory(Accessory),
    Reacts(bool),
    QuietHours(bool),
    Walks(bool),
    Recap(bool),
    Celebrates(bool),
    Nudges(bool),
    Sound(bool),
    Size(PipSize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PipPrefs {
    pub coat: Coat,
    pub accessory: Accessory,
    pub size: PipSize,
    pub reacts: bool,
    pub walks: bool,
    pub recap: bool,
    pub celebrates: bool,
    pub nudges: bool,
    pub sound: bool,
    pub match_accent: bool,
    pub quiet_hours: bool,
    pub quiet_from: String,
    pub quiet_to: String,
    /// When the focus timer Pip counts down ends, in Unix milliseconds; 0 when none runs.
    pub focus_until: i64,
    /// Whether Pip has introduced itself.
    pub intro_seen: bool,
    /// Where Pip was left, as a share of the room across and down the window; None is its corner.
    pub spot: Option<(f32, f32)>,
    /// The saved keys this version does not know, kept as they were read.
    extra: Map<String, Value>,
}

/// The saved keys this version reads; any other one is kept as it was.
const KNOWN_KEYS: [&str; 17] = [
    "focusUntil",
    "introSeen",
    "x",
    "y",
    "walks",
    "recap",
    "celebrates",
    "nudges",
    "sound",
    "palette",
    "accessory",
    "size",
    "reacts",
    "matchAccent",
    "quietHours",
    "quietFrom",
    "quietTo",
];

impl Default for PipPrefs {
    fn default() -> Self {
        Self {
            coat: Coat::Mint,
            accessory: Accessory::None,
            size: PipSize::Medium,
            reacts: true,
            walks: true,
            recap: true,
            celebrates: true,
            nudges: true,
            sound: false,
            match_accent: false,
            quiet_hours: false,
            quiet_from: "22:00".into(),
            quiet_to: "07:00".into(),
            focus_until: 0,
            intro_seen: false,
            spot: None,
            extra: Map::new(),
        }
    }
}

fn share(value: &Value, key: &str) -> Option<f32> {
    value
        .get(key)
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite())
        .map(|number| number.clamp(0.0, 1.0) as f32)
}

/// Minutes since midnight now, local time.
pub fn minute_of_day() -> u32 {
    use chrono::Timelike;
    let now = chrono::Local::now().time();
    now.hour() * 60 + now.minute()
}

/// Minutes since midnight of a "HH:MM" time.
pub fn clock_minutes(clock: &str) -> Option<u32> {
    let (hours, minutes) = clock.split_once(':')?;
    let digits = |text: &str| text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit());
    if !digits(hours) || !digits(minutes) {
        return None;
    }
    let (hours, minutes) = (hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

impl PipPrefs {
    /// Reads the saved value; anything unreadable takes its default.
    pub fn from_value(value: &Value) -> Self {
        let base = Self::default();
        let text = |key: &str| value.get(key).and_then(Value::as_str);
        let flag =
            |key: &str, fallback: bool| value.get(key).and_then(Value::as_bool).unwrap_or(fallback);
        let clock = |key: &str, fallback: String| {
            text(key)
                .filter(|time| clock_minutes(time).is_some())
                .map_or(fallback, str::to_string)
        };
        Self {
            coat: text("palette").and_then(Coat::from_id).unwrap_or(base.coat),
            accessory: text("accessory")
                .and_then(Accessory::from_id)
                .unwrap_or(base.accessory),
            size: text("size").and_then(PipSize::from_id).unwrap_or(base.size),
            reacts: flag("reacts", base.reacts),
            walks: flag("walks", base.walks),
            recap: flag("recap", base.recap),
            celebrates: flag("celebrates", base.celebrates),
            nudges: flag("nudges", base.nudges),
            sound: flag("sound", base.sound),
            match_accent: flag("matchAccent", base.match_accent),
            quiet_hours: flag("quietHours", base.quiet_hours),
            quiet_from: clock("quietFrom", base.quiet_from),
            quiet_to: clock("quietTo", base.quiet_to),
            focus_until: value
                .get("focusUntil")
                .and_then(Value::as_i64)
                .map_or(0, |until| until.max(0)),
            intro_seen: flag("introSeen", base.intro_seen),
            spot: share(value, "x").zip(share(value, "y")),
            extra: value.as_object().map_or_else(Map::new, |saved| {
                saved
                    .iter()
                    .filter(|(key, _)| !KNOWN_KEYS.contains(&key.as_str()))
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect()
            }),
        }
    }

    /// The value saved under `companion`.
    pub fn to_value(&self) -> Value {
        let mut object = self.extra.clone();
        for (key, value) in [
            ("palette", Value::from(self.coat.id())),
            ("accessory", Value::from(self.accessory.id())),
            ("size", Value::from(self.size.id())),
            ("reacts", Value::from(self.reacts)),
            ("walks", Value::from(self.walks)),
            ("recap", Value::from(self.recap)),
            ("celebrates", Value::from(self.celebrates)),
            ("nudges", Value::from(self.nudges)),
            ("sound", Value::from(self.sound)),
            ("matchAccent", Value::from(self.match_accent)),
            ("quietHours", Value::from(self.quiet_hours)),
            ("quietFrom", Value::from(self.quiet_from.as_str())),
            ("quietTo", Value::from(self.quiet_to.as_str())),
            ("focusUntil", Value::from(self.focus_until)),
            ("introSeen", Value::from(self.intro_seen)),
        ] {
            object.insert(key.to_string(), value);
        }
        if let Some((x, y)) = self.spot {
            object.insert("x".to_string(), Value::from(f64::from(x)));
            object.insert("y".to_string(), Value::from(f64::from(y)));
        }
        Value::Object(object)
    }

    pub fn changed(&self, change: PipChange) -> Self {
        let mut next = self.clone();
        match change {
            PipChange::Coat(coat) => {
                next.coat = coat;
                next.match_accent = false;
            }
            PipChange::MatchAccent(on) => next.match_accent = on,
            PipChange::Accessory(accessory) => next.accessory = accessory,
            PipChange::Reacts(on) => next.reacts = on,
            PipChange::QuietHours(on) => next.quiet_hours = on,
            PipChange::Walks(on) => next.walks = on,
            PipChange::Recap(on) => next.recap = on,
            PipChange::Celebrates(on) => next.celebrates = on,
            PipChange::Nudges(on) => next.nudges = on,
            PipChange::Sound(on) => next.sound = on,
            PipChange::Size(size) => next.size = size,
        }
        next
    }

    /// The coat worn now: the chosen one, or the one that follows the accent.
    pub fn worn(&self, ember: bool) -> Coat {
        match (self.match_accent, ember) {
            (false, _) => self.coat,
            (true, true) => Coat::Peach,
            (true, false) => Coat::Mint,
        }
    }

    /// Whether `minute` of the day falls in the quiet window, which may wrap past midnight.
    pub fn quiet_at(&self, minute: u32) -> bool {
        let (Some(from), Some(to)) = (
            clock_minutes(&self.quiet_from),
            clock_minutes(&self.quiet_to),
        ) else {
            return false;
        };
        if !self.quiet_hours || from == to {
            false
        } else if from < to {
            minute >= from && minute < to
        } else {
            minute >= from || minute < to
        }
    }

    /// The mood Pip shows: it sits still when it does not react, and only a session that needs the
    /// person wakes it in quiet hours.
    pub fn mood(&self, sessions: Mood, minute: u32) -> Mood {
        if !self.reacts {
            Mood::Idle
        } else if sessions != Mood::Waiting && self.quiet_at(minute) {
            Mood::Sleeping
        } else {
            sessions
        }
    }
}
