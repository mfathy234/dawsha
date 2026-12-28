//! "Tell me early": a message when a project passes the person's amount in a week, or when a usage limit will run out
//! before it resets. It never stops a session.

use serde_json::{json, Value};

const TOLD_MAX: usize = 200;
const MAX_USD: f64 = 1_000_000.0;
const HOUR: i64 = 3_600_000;
const WEEK: i64 = 7 * 24 * HOUR;
const FIVE_HOURS: i64 = 5 * HOUR;

/// What the person asked to be told, and what they were already told.
#[derive(Debug, Clone, PartialEq)]
pub struct TellEarly {
    /// The amount a project may pass in a week; none until the person sets one.
    pub amount_usd: Option<f64>,
    pub project_on: bool,
    pub limits_on: bool,
    /// One key per message sent, newest last.
    told: Vec<String>,
}

impl Default for TellEarly {
    fn default() -> Self {
        Self {
            amount_usd: None,
            project_on: false,
            limits_on: true,
            told: Vec::new(),
        }
    }
}

fn usable(amount: f64) -> bool {
    amount > 0.0 && amount <= MAX_USD
}

impl TellEarly {
    /// Anything damaged reads as off.
    pub fn parse(value: &Value) -> Self {
        let on = |key: &str| value.get(key).and_then(Value::as_bool) == Some(true);
        let amount_usd = value
            .get("amountUsd")
            .and_then(Value::as_f64)
            .filter(|amount| usable(*amount));
        let told = value
            .get("told")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|key| key.as_str().map(str::to_string))
            .take(TOLD_MAX)
            .collect();
        Self {
            amount_usd,
            project_on: on("project") && amount_usd.is_some(),
            limits_on: on("limits"),
            told,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "amountUsd": self.amount_usd,
            "project": self.project_on,
            "limits": self.limits_on,
            "told": self.told,
        })
    }

    /// The amount to watch, when the person turned it on.
    pub fn watched(&self) -> Option<f64> {
        self.amount_usd.filter(|_| self.project_on)
    }

    pub fn was_told(&self, key: &str) -> bool {
        self.told.iter().any(|told| told == key)
    }

    pub fn set_told(&mut self, key: String) {
        self.told.push(key);
        let extra = self.told.len().saturating_sub(TOLD_MAX);
        self.told.drain(..extra);
    }
}

/// Where a limit window is heading at the pace it has had since it began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outlook {
    /// It runs out at this time, before it resets.
    RunsOut { at: i64, early: i64 },
    /// It lasts; about this much is used when it resets.
    Lasts { percent: f64 },
}

/// How long a window of this key is.
pub fn window_length(key: &str) -> Option<i64> {
    match key {
        "five_hour" => Some(FIVE_HOURS),
        "seven_day" => Some(WEEK),
        _ => None,
    }
}

/// None without a reset time, after it, or while the window is too young to say anything about.
pub fn outlook(key: &str, percent: f64, resets_at: Option<i64>, now: i64) -> Option<Outlook> {
    let length = window_length(key)?;
    let resets_at = resets_at.filter(|at| *at > now)?;
    let passed = length - (resets_at - now);
    if passed < length / 20 {
        return None;
    }
    if percent >= 100.0 {
        return Some(Outlook::RunsOut {
            at: now,
            early: resets_at - now,
        });
    }
    let whole = percent.max(0.0) * length as f64 / passed as f64;
    if whole <= 100.0 {
        return Some(Outlook::Lasts { percent: whole });
    }
    let left = ((100.0 - percent) * passed as f64 / percent) as i64;
    Some(Outlook::RunsOut {
        at: now + left,
        early: resets_at - now - left,
    })
}
