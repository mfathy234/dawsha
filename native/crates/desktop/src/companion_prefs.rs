//! How Pip looks and behaves, kept under `companion` with Dawsha 1's names. Pure.

use crate::companion::Mood;
use serde_json::{Map, Value};

/// The companions; a person has one, and may give it another one for company.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Who {
    #[default]
    Pip,
    Mishmish,
    Nilo,
    Pim,
    Fen,
    Dot,
    Claude,
    Codex,
    Antigravity,
    Mar3y,
}

/// The coats: five for Pip, five for Mishmish, three each for the others and one for Mar3y, in the
/// order of [`Who`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Coat {
    #[default]
    Mint,
    Sky,
    Peach,
    Lilac,
    Graphite,
    Apricot,
    Cream,
    Smoke,
    Cocoa,
    Sage,
    Berry,
    Ocean,
    Dusk,
    Marigold,
    Pine,
    Plum,
    Clover,
    Coral,
    Twilight,
    Azure,
    Grape,
    Jade,
    Terracotta,
    Moss,
    Denim,
    Iris,
    Lagoon,
    Orchid,
    Prism,
    Sunset,
    Glacier,
    Snow,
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
    Crown,
    Flower,
    BowTie,
}

/// How two companions get on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bond {
    #[default]
    Love,
    Bicker,
    Fight,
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

            pub fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|item| item.id() == id)
            }
        }
    };
}

saved_names!(
    Who,
    (Pip, "pip", "Pip"),
    (Mishmish, "mishmish", "Mishmish"),
    (Nilo, "nilo", "Nilo"),
    (Pim, "pim", "Pim"),
    (Fen, "fen", "Fen"),
    (Dot, "dot", "Dot"),
    (Claude, "claude", "Claude"),
    (Codex, "codex", "Codex"),
    (Antigravity, "antigravity", "Antigravity"),
    (Mar3y, "mar3y", "Mar3y")
);
saved_names!(
    Coat,
    (Mint, "mint", "Mint"),
    (Sky, "sky", "Sky"),
    (Peach, "peach", "Peach"),
    (Lilac, "lilac", "Lilac"),
    (Graphite, "graphite", "Graphite"),
    (Apricot, "apricot", "Apricot"),
    (Cream, "cream", "Cream"),
    (Smoke, "smoke", "Smoke"),
    (Cocoa, "cocoa", "Cocoa"),
    (Sage, "sage", "Sage"),
    (Berry, "berry", "Berry"),
    (Ocean, "ocean", "Ocean"),
    (Dusk, "dusk", "Dusk"),
    (Marigold, "marigold", "Marigold"),
    (Pine, "pine", "Pine"),
    (Plum, "plum", "Plum"),
    (Clover, "clover", "Clover"),
    (Coral, "coral", "Coral"),
    (Twilight, "twilight", "Twilight"),
    (Azure, "azure", "Azure"),
    (Grape, "grape", "Grape"),
    (Jade, "jade", "Jade"),
    (Terracotta, "terracotta", "Terracotta"),
    (Moss, "moss", "Moss"),
    (Denim, "denim", "Denim"),
    (Iris, "iris", "Iris"),
    (Lagoon, "lagoon", "Lagoon"),
    (Orchid, "orchid", "Orchid"),
    (Prism, "prism", "Prism"),
    (Sunset, "sunset", "Sunset"),
    (Glacier, "glacier", "Glacier"),
    (Snow, "snow", "Snow")
);
saved_names!(
    Accessory,
    (None, "none", "None"),
    (Bow, "bow", "Bow"),
    (Cap, "cap", "Cap"),
    (Glasses, "glasses", "Glasses"),
    (Scarf, "scarf", "Scarf"),
    (Headphones, "headphones", "Headphones"),
    (PartyHat, "party-hat", "Party hat"),
    (Crown, "crown", "Crown"),
    (Flower, "flower", "Flower"),
    (BowTie, "bow-tie", "Bow tie")
);
saved_names!(
    Bond,
    (Love, "love", "Love"),
    (Bicker, "bicker", "Bicker"),
    (Fight, "fight", "Fight")
);
saved_names!(
    PipSize,
    (Small, "small", "Small"),
    (Medium, "medium", "Medium"),
    (Large, "large", "Large")
);

/// What is saved of one companion's colours: its key, where its coats lie in [`Coat::ALL`], the coat it starts
/// in and the ones that follow the emerald and the ember accent.
struct Wardrobe {
    key: &'static str,
    coats: (usize, usize),
    start: Coat,
    emerald: Coat,
    ember: Coat,
}

/// In the order of [`Who::ALL`].
const WARDROBES: [Wardrobe; Who::ALL.len()] = {
    const fn of(
        key: &'static str,
        coats: (usize, usize),
        [start, emerald, ember]: [Coat; 3],
    ) -> Wardrobe {
        Wardrobe {
            key,
            coats,
            start,
            emerald,
            ember,
        }
    }
    use Coat::*;
    [
        of("palette", (0, 5), [Mint, Mint, Peach]),
        of("catPalette", (5, 10), [Apricot, Sage, Apricot]),
        of("niloPalette", (10, 13), [Berry, Ocean, Berry]),
        of("pimPalette", (13, 16), [Marigold, Pine, Marigold]),
        of("fenPalette", (16, 19), [Clover, Clover, Twilight]),
        of("dotPalette", (19, 22), [Azure, Jade, Azure]),
        of("claudePalette", (22, 25), [Terracotta, Moss, Terracotta]),
        of("codexPalette", (25, 28), [Iris, Lagoon, Iris]),
        of("antigravityPalette", (28, 31), [Prism, Glacier, Sunset]),
        of("mar3yPalette", (31, 32), [Snow; 3]),
    ]
};

impl Who {
    fn wardrobe(self) -> &'static Wardrobe {
        &WARDROBES[self as usize]
    }
}

impl Coat {
    /// The coats `who` can wear.
    pub fn of(who: Who) -> &'static [Self] {
        let (from, to) = who.wardrobe().coats;
        &Self::ALL[from..to]
    }

    fn saved(who: Who, id: &str) -> Option<Self> {
        Self::from_id(id).filter(|coat| Self::of(who).contains(coat))
    }
}

impl Accessory {
    /// Whether `who` can wear it: a hood, a bobble hat, a sprout or an antenna leaves no room for some.
    pub fn fits(self, who: Who) -> bool {
        match who {
            Who::Pip | Who::Mishmish | Who::Mar3y => true,
            Who::Nilo | Who::Fen => matches!(
                self,
                Self::None | Self::Bow | Self::Glasses | Self::Flower | Self::BowTie
            ),
            Who::Pim => matches!(self, Self::None | Self::Glasses | Self::Flower),
            Who::Dot => matches!(self, Self::None | Self::Bow | Self::Flower),
            Who::Claude => !matches!(self, Self::Cap | Self::Scarf | Self::PartyHat),
            Who::Codex => !matches!(
                self,
                Self::Cap | Self::Scarf | Self::PartyHat | Self::Glasses
            ),
            Who::Antigravity => {
                matches!(self, Self::None | Self::Bow | Self::Glasses | Self::Flower)
            }
        }
    }
}

impl PipSize {
    pub fn pixels(self) -> f32 {
        match self {
            Self::Small => 48.0,
            Self::Medium => 64.0,
            Self::Large => 88.0,
        }
    }
}

/// One choice made in the Customize dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipChange {
    Who(Who),
    /// The second companion; none leaves the first alone.
    With(Option<Who>),
    Bond(Bond),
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
    pub who: Who,
    /// The companion beside it, never the same one.
    pub with: Option<Who>,
    pub bond: Bond,
    /// Each companion's coat, in the order of [`Who::ALL`].
    pub coats: [Coat; Who::ALL.len()],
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
const KNOWN_KEYS: [&str; 29] = [
    "who",
    "with",
    "bond",
    "catPalette",
    "niloPalette",
    "pimPalette",
    "fenPalette",
    "dotPalette",
    "claudePalette",
    "codexPalette",
    "antigravityPalette",
    "mar3yPalette",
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
            who: Who::Pip,
            with: None,
            bond: Bond::Love,
            coats: WARDROBES.map(|wardrobe| wardrobe.start),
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
        let who = text("who").and_then(Who::from_id).unwrap_or(base.who);
        Self {
            who,
            with: text("with")
                .and_then(Who::from_id)
                .filter(|with| *with != who),
            bond: text("bond").and_then(Bond::from_id).unwrap_or(base.bond),
            coats: std::array::from_fn(|at| {
                let who = Who::ALL[at];
                text(who.wardrobe().key)
                    .and_then(|id| Coat::saved(who, id))
                    .unwrap_or(base.coats[at])
            }),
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
            ("who", Value::from(self.who.id())),
            ("with", Value::from(self.with.map(Who::id))),
            ("bond", Value::from(self.bond.id())),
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
        for (wardrobe, coat) in WARDROBES.iter().zip(self.coats) {
            object.insert(wardrobe.key.to_string(), Value::from(coat.id()));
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
            // Picking the one that is already there swaps the two.
            PipChange::Who(who) => {
                if next.with == Some(who) {
                    next.with = Some(next.who);
                }
                next.who = who;
            }
            PipChange::With(with) => {
                if with == Some(next.who) {
                    next.who = next.with.unwrap_or(next.who);
                }
                next.with = with.filter(|with| *with != next.who);
            }
            PipChange::Bond(bond) => next.bond = bond,
            PipChange::Coat(coat) => {
                if let Some(&who) = Who::ALL.iter().find(|&&who| Coat::of(who).contains(&coat)) {
                    next.coats[who as usize] = coat;
                }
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
        let wardrobe = self.who.wardrobe();
        match (self.match_accent, ember) {
            (false, _) => self.coats[self.who as usize],
            (true, true) => wardrobe.ember,
            (true, false) => wardrobe.emerald,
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
