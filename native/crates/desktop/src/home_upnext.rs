//! Home's "Up next" widget: the limit windows that reset later on, soonest first. Scheduled runs join them
//! through [`with_runs`]. Pure, so the order and the wording are tested without a window.

use crate::accounts_view::AccountsView;
use chrono::{Local, TimeZone};

/// The most slots the widget shows at once.
pub const SHOWN: usize = 2;

/// One thing coming up: when it happens, its title and a line of detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub at: i64,
    pub title: String,
    pub sub: String,
}

/// Every window that resets after `now`, as a slot, soonest first; ties keep the order the accounts are listed in.
pub fn up_next(view: Option<&AccountsView>, now: i64) -> Vec<Slot> {
    let mut slots: Vec<Slot> = view.map_or_else(Vec::new, |view| {
        view.rows
            .iter()
            .flat_map(|row| {
                row.limits.iter().filter_map(|bar| {
                    bar.resets_at.filter(|at| *at > now).map(|at| Slot {
                        at,
                        title: "Claude Code resets".to_string(),
                        sub: format!("{} limit · {}", bar.label, row.name),
                    })
                })
            })
            .collect()
    });
    slots.sort_by_key(|slot| slot.at);
    slots
}

/// The resets and the scheduled runs as one list, soonest first.
pub fn with_runs(mut slots: Vec<Slot>, runs: Vec<Slot>) -> Vec<Slot> {
    slots.extend(runs);
    slots.sort_by_key(|slot| slot.at);
    slots
}

/// The time a slot happens: "22:40" on the same day, otherwise the short weekday such as "Mon".
pub fn when_text(at: i64, now: i64) -> String {
    let Some(moment) = Local.timestamp_millis_opt(at).single() else {
        return String::new();
    };
    let today = Local.timestamp_millis_opt(now).single();
    if today.is_some_and(|today| today.date_naive() == moment.date_naive()) {
        moment.format("%H:%M").to_string()
    } else {
        moment.format("%a").to_string()
    }
}

/// The chip above the list: "2 ahead", or "Nothing queued" when there is nothing.
pub fn count_text(count: usize) -> String {
    if count == 0 {
        "Nothing queued".to_string()
    } else {
        format!("{count} ahead")
    }
}
