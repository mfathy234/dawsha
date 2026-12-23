//! Five-field cron expressions: the released app's checks, its sentence and the next runs.

use crate::time::CronDescription;
use chrono::{DateTime, Datelike, Timelike, Utc};
use std::collections::BTreeSet;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTH_DAYS: [u32; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
const YEARS: i64 = 28;

struct Field {
    name: &'static str,
    min: u32,
    max: u32,
    /// Names accepted for values, the first standing for `min`.
    aliases: &'static [&'static str],
}

impl Field {
    fn token(&self, token: &str) -> Option<u32> {
        let named = self
            .aliases
            .iter()
            .position(|name| name.eq_ignore_ascii_case(token));
        if let Some(at) = named {
            return u32::try_from(at).ok().map(|at| at + self.min);
        }
        if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        token
            .parse()
            .ok()
            .filter(|value| (self.min..=self.max).contains(value))
    }

    fn part(&self, part: &str, values: &mut BTreeSet<u32>) -> Result<(), String> {
        let Field { name, min, max, .. } = *self;
        if part.is_empty() {
            return Err(format!("Empty item in {name} field."));
        }
        let mut pieces = part.split('/');
        let base = pieces.next().unwrap_or_default();
        let step = pieces.next();
        if pieces.next().is_some() {
            return Err(format!("Invalid step syntax \"{part}\" in {name} field."));
        }
        let by = match step {
            None => 1,
            Some(text) if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) => {
                text.parse::<usize>().unwrap_or(usize::MAX)
            }
            Some(text) => return Err(format!("Invalid step \"{text}\" in {name} field.")),
        };
        if by < 1 {
            return Err(format!("Step must be at least 1 in {name} field."));
        }
        let (first, last) = if base == "*" {
            (min, max)
        } else if let Some((from, to)) = base.split_once('-') {
            match (self.token(from), self.token(to)) {
                (Some(from), Some(to)) if from <= to => (from, to),
                _ => {
                    return Err(format!(
                        "Invalid range \"{base}\" in {name} field (expected {min}-{max})."
                    ))
                }
            }
        } else {
            let one = self.token(base).ok_or_else(|| {
                format!("Invalid value \"{base}\" in {name} field (expected {min}-{max}).")
            })?;
            (one, if step.is_some() { max } else { one })
        };
        values.extend((first..=last).step_by(by));
        Ok(())
    }

    fn values(&self, text: &str) -> Result<BTreeSet<u32>, String> {
        let mut values = BTreeSet::new();
        for part in text.split(',') {
            self.part(part, &mut values)?;
        }
        Ok(values)
    }
}

struct Schedule {
    fields: [String; 5],
    minutes: BTreeSet<u32>,
    hours: BTreeSet<u32>,
    days: BTreeSet<u32>,
    months: BTreeSet<u32>,
    weekdays: BTreeSet<u32>,
}

fn listed(values: &BTreeSet<u32>, word: impl Fn(u32) -> String) -> String {
    values
        .iter()
        .map(|value| word(*value))
        .collect::<Vec<_>>()
        .join(", ")
}

fn named(names: &[&str], at: u32) -> String {
    names.get(at as usize).copied().unwrap_or_default().into()
}

fn step_of(field: &str) -> Option<&str> {
    field
        .strip_prefix("*/")
        .filter(|step| !step.is_empty() && step.bytes().all(|b| b.is_ascii_digit()))
}

impl Schedule {
    /// The sentences for the plain cases.
    fn short(&self) -> Option<String> {
        let [minute, hour, day, month, weekday] = &self.fields;
        if day != "*" || month != "*" || weekday != "*" {
            return None;
        }
        if hour == "*" {
            if minute == "*" {
                return Some("Every minute (UTC)".into());
            }
            if let Some(step) = step_of(minute) {
                return Some(format!("Every {step} minutes (UTC)"));
            }
        }
        let mut minutes = self.minutes.iter();
        let (Some(at), None) = (minutes.next(), minutes.next()) else {
            return None;
        };
        if hour == "*" {
            return Some(format!("Every hour at minute {at:02} (UTC)"));
        }
        if let Some(step) = step_of(hour) {
            return Some(format!("Every {step} hours at minute {at:02} (UTC)"));
        }
        let mut hours = self.hours.iter();
        match (hours.next(), hours.next()) {
            (Some(hour), None) => Some(format!("Every day at {hour:02}:{at:02} UTC")),
            _ => None,
        }
    }

    fn sentence(&self) -> String {
        if let Some(short) = self.short() {
            return short;
        }
        let [minute, hour, day, month, weekday] = &self.fields;
        let two = |value: u32| format!("{value:02}");
        let once = self.minutes.len() == 1 && self.hours.len() == 1;
        let mut parts = Vec::new();
        if minute == "*" {
            parts.push("every minute".to_owned());
        } else if let Some(step) = step_of(minute) {
            parts.push(format!("every {step} minutes"));
        } else if once {
            parts.push(format!(
                "at {}:{} UTC",
                listed(&self.hours, two),
                listed(&self.minutes, two)
            ));
        } else {
            parts.push(format!("at minute {}", listed(&self.minutes, two)));
        }
        if !once {
            if hour == "*" {
                parts.push("of every hour".into());
            } else if let Some(step) = step_of(hour) {
                parts.push(format!("every {step} hours"));
            } else {
                parts.push(format!("past hour {} UTC", listed(&self.hours, two)));
            }
        }
        let weekdays = listed(&self.weekdays, |value| named(&DAYS, value));
        let days = listed(&self.days, |value| value.to_string());
        if day != "*" && weekday != "*" {
            parts.push(format!("on day {days} or {weekdays}"));
        } else {
            if day != "*" {
                parts.push(format!("on day {days} of the month"));
            }
            if weekday != "*" {
                parts.push(format!("on {weekdays}"));
            }
        }
        if month != "*" {
            let months = listed(&self.months, |value| {
                named(&MONTHS, value.saturating_sub(1))
            });
            parts.push(format!("in {months}"));
        }
        let text = parts.join(", ");
        let mut chars = text.chars();
        chars.next().map_or_else(String::new, |first| {
            format!("{}{}", first.to_uppercase(), chars.as_str())
        })
    }

    fn day_matches(&self, date: &DateTime<Utc>) -> bool {
        let day = self.days.contains(&date.day());
        let weekday = self
            .weekdays
            .contains(&date.weekday().num_days_from_sunday());
        let either = self.fields[2] != "*" && self.fields[4] != "*";
        self.months.contains(&date.month())
            && if either {
                day || weekday
            } else {
                day && weekday
            }
    }

    /// The next `count` matching minutes, skipping days and hours that cannot match.
    fn runs(&self, from_ms: i64, count: usize) -> Result<Vec<i64>, String> {
        let start = from_ms
            .div_euclid(60_000)
            .saturating_add(1)
            .saturating_mul(60);
        let end = start.saturating_add(YEARS * 366 * 86_400);
        let mut cursor = start;
        let mut runs = Vec::new();
        while cursor < end && runs.len() < count {
            let date = DateTime::<Utc>::from_timestamp(cursor, 0)
                .ok_or_else(|| "Invalid start date.".to_string())?;
            let step = if !self.day_matches(&date) {
                86_400 - cursor.rem_euclid(86_400)
            } else if !self.hours.contains(&date.hour()) {
                3_600 - cursor.rem_euclid(3_600)
            } else {
                if self.minutes.contains(&date.minute()) {
                    runs.push(cursor.saturating_mul(1000));
                }
                60
            };
            cursor = cursor.saturating_add(step);
        }
        Ok(runs)
    }

    /// Whether some month has one of the listed days.
    fn possible(&self) -> bool {
        self.fields[4] != "*"
            || self.months.iter().any(|month| {
                let longest = MONTH_DAYS
                    .get(month.saturating_sub(1) as usize)
                    .copied()
                    .unwrap_or_default();
                self.days.iter().any(|day| *day <= longest)
            })
    }
}

/// Describes a five-field cron expression and returns upcoming UTC minute matches.
pub fn describe_cron(
    expression: &str,
    from_ms: i64,
    count: usize,
) -> Result<CronDescription, String> {
    let parts: Vec<&str> = expression.split_whitespace().collect();
    if parts.is_empty() {
        return Err("Enter a 5-field cron expression (min hour day month weekday).".into());
    }
    let Ok(fields) = <[&str; 5]>::try_from(parts.as_slice()) else {
        return Err(format!(
            "Expected 5 cron fields (min hour dom month dow), got {}.",
            parts.len()
        ));
    };
    let field = |name, min, max, aliases| Field {
        name,
        min,
        max,
        aliases,
    };
    let months: &[&str] = &MONTHS;
    let days: &[&str] = &DAYS;
    let minutes = field("minute", 0, 59, &[]).values(fields[0])?;
    let hours = field("hour", 0, 23, &[]).values(fields[1])?;
    let month_days = field("day-of-month", 1, 31, &[]).values(fields[2])?;
    let months = field("month", 1, 12, months).values(fields[3])?;
    let weekdays = field("day-of-week", 0, 7, days)
        .values(fields[4])?
        .into_iter()
        .map(|value| value % 7)
        .collect();
    let schedule = Schedule {
        fields: fields.map(str::to_owned),
        minutes,
        hours,
        days: month_days,
        months,
        weekdays,
    };
    if !schedule.possible() {
        return Err("This cron schedule never matches a valid calendar date.".into());
    }
    let count = count.min(50);
    let runs_ms = schedule.runs(from_ms, count)?;
    if runs_ms.is_empty() && count > 0 {
        return Err("No matching run dates found within the next 28 years.".into());
    }
    Ok(CronDescription {
        description: schedule.sentence(),
        runs_ms,
    })
}
