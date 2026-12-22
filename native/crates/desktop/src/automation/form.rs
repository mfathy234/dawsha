//! The checks of the schedule form, with Electron's words.

use super::saved::{Agent, Schedule};
use super::schedules::instant;
use super::{clean_prompt, title_of, PROMPT_MAX};
use chrono::{NaiveDateTime, TimeZone};

const NAME_MAX: usize = 40;

/// What the form holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub name: String,
    pub project: String,
    pub agent: Agent,
    pub prompt: String,
    pub once: bool,
    pub days: Vec<u8>,
    /// "HH:mm".
    pub time: String,
    /// "YYYY-MM-DD HH:mm" in local time.
    pub date: String,
    pub worktree: bool,
}

fn time_of(text: &str) -> Option<(u8, u8)> {
    let (hour, minute) = text.trim().split_once(':')?;
    let digits = |part: &str| part.chars().all(|c| c.is_ascii_digit());
    if hour.is_empty() || hour.len() > 2 || minute.len() != 2 || !digits(hour) || !digits(minute) {
        return None;
    }
    let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour <= 23 && minute <= 59).then_some((hour, minute))
}

fn date_of<Z: TimeZone>(text: &str, zone: &Z) -> Option<i64> {
    let text = text.trim().replace('T', " ");
    let local = NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M").ok()?;
    instant(zone, local)
}

/// The schedule the form describes. An edit keeps its history and whether it is on, and its check
/// clock restarts at `now`.
pub fn build<Z: TimeZone>(
    form: &Form,
    id: String,
    existing: Option<&Schedule>,
    now: i64,
    zone: &Z,
) -> Result<Schedule, &'static str> {
    let prompt = clean_prompt(&form.prompt);
    if prompt.is_empty() {
        return Err("Enter the prompt to send.");
    }
    if prompt.chars().count() > PROMPT_MAX {
        return Err("The prompt is longer than 8000 characters.");
    }
    let name = match form.name.trim() {
        "" => title_of(prompt.lines().next().unwrap_or_default(), NAME_MAX),
        name => name.chars().take(120).collect(),
    };
    let mut days = Vec::new();
    let (mut hour, mut minute, mut once_at) = (0, 0, None);
    if form.once {
        let at = date_of(&form.date, zone).ok_or("Choose the date and time to run.")?;
        if at <= now {
            return Err("Choose a time in the future.");
        }
        once_at = Some(at);
    } else {
        (hour, minute) = time_of(&form.time).ok_or("Choose the time of day.")?;
        if form.days.is_empty() {
            return Err("Choose at least one weekday.");
        }
        days.clone_from(&form.days);
        days.sort_unstable();
        days.dedup();
    }
    Ok(Schedule {
        id,
        name,
        project: form.project.clone(),
        agent: form.agent,
        prompt,
        days,
        hour,
        minute,
        once_at,
        worktree: form.worktree,
        enabled: existing.is_none_or(|s| s.enabled),
        last_run_at: existing.and_then(|s| s.last_run_at),
        last_checked_at: Some(now),
        runs: existing.map(|s| s.runs.clone()).unwrap_or_default(),
        extra: existing.map(|s| s.extra.clone()).unwrap_or_default(),
    })
}
