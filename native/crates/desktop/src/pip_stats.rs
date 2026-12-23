//! Pip's counters for today (cheers, pets, naps) and its streak of days with a cheer, kept under `pipStats`
//! with the rules of the Electron app. Pure.

use chrono::{Days, NaiveDate};
use serde_json::{json, Value};

/// What is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    Cheer,
    Pet,
    Nap,
}

/// The counters of one day; an empty `day` means nothing was ever counted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PipStats {
    day: String,
    pub cheers: u32,
    pub pets: u32,
    pub naps: u32,
    streak: u32,
    last_cheer_day: String,
}

/// The day `date` as it is saved.
pub fn day_key(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn yesterday(date: NaiveDate) -> String {
    date.checked_sub_days(Days::new(1))
        .map(day_key)
        .unwrap_or_default()
}

impl PipStats {
    /// The counters as they stand on `date`: yesterday's numbers are dropped, the streak is kept.
    pub fn on(&self, date: NaiveDate) -> Self {
        let today = day_key(date);
        if self.day == today {
            return self.clone();
        }
        Self {
            day: today,
            streak: self.streak,
            last_cheer_day: self.last_cheer_day.clone(),
            ..Self::default()
        }
    }

    /// With one more `stat` on `date`.
    pub fn bumped(&self, stat: Stat, date: NaiveDate) -> Self {
        let mut next = self.on(date);
        match stat {
            Stat::Pet => next.pets = next.pets.saturating_add(1),
            Stat::Nap => next.naps = next.naps.saturating_add(1),
            Stat::Cheer => {
                next.cheers = next.cheers.saturating_add(1);
                if next.last_cheer_day != next.day {
                    next.streak = if next.last_cheer_day == yesterday(date) {
                        next.streak.saturating_add(1)
                    } else {
                        1
                    };
                    next.last_cheer_day = next.day.clone();
                }
            }
        }
        next
    }

    /// The streak on `date`: a missed day ends it.
    pub fn streak_on(&self, date: NaiveDate) -> u32 {
        if self.last_cheer_day == day_key(date) || self.last_cheer_day == yesterday(date) {
            self.streak
        } else {
            0
        }
    }

    /// Reads the saved value.
    pub fn from_value(value: &Value) -> Self {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let count = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_u64)
                .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX))
        };
        Self {
            day: text("day"),
            cheers: count("cheers"),
            pets: count("pets"),
            naps: count("naps"),
            streak: count("streak"),
            last_cheer_day: text("lastCheerDay"),
        }
    }

    /// The saved value.
    pub fn to_value(&self) -> Value {
        json!({
            "day": self.day,
            "cheers": self.cheers,
            "pets": self.pets,
            "naps": self.naps,
            "streak": self.streak,
            "lastCheerDay": self.last_cheer_day,
        })
    }
}
