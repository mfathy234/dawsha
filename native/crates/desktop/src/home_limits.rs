//! Home's limits widget: one card per saved account, leading with the limit window closest to its cap. Pure, so the bar
//! values are tested without a window. Only names and percentages leave this module; no login or organization id does.

use crate::accounts_view::{AccountRow, AccountsView, LimitBar};

/// One account's card: its name, whether Claude Code is signed in with it, and the window it leads with.
#[derive(Clone, Debug, PartialEq)]
pub struct LimitCard {
    pub name: String,
    pub active: bool,
    pub needs_login: bool,
    pub lead: Option<LeadBar>,
}

/// The window a card leads with: its name, the used share as a whole percent and its reset sentence.
#[derive(Clone, Debug, PartialEq)]
pub struct LeadBar {
    pub label: String,
    pub percent: u8,
    pub reset: String,
}

/// The used share as a whole percent, kept between 0 and 100; a value that is not finite reads as 0.
pub fn whole_percent(value: f64) -> u8 {
    if !value.is_finite() {
        return 0;
    }
    value.clamp(0.0, 100.0).round() as u8
}

/// The window a card leads with: among the windows not yet reset, the one closest to its cap; when every window has
/// reset, among all of them. None when the account has no window.
pub fn lead_bar(bars: &[LimitBar], now: i64) -> Option<&LimitBar> {
    let open: Vec<&LimitBar> = bars
        .iter()
        .filter(|bar| bar.resets_at.is_none_or(|at| at > now))
        .collect();
    let pool: Vec<&LimitBar> = if open.is_empty() {
        bars.iter().collect()
    } else {
        open
    };
    pool.into_iter().reduce(|best, bar| {
        if bar.percent > best.percent {
            bar
        } else {
            best
        }
    })
}

/// The cards for the accounts, in the order the accounts are listed.
pub fn limit_cards(view: &AccountsView, now: i64) -> Vec<LimitCard> {
    view.rows.iter().map(|row| card(row, now)).collect()
}

fn card(row: &AccountRow, now: i64) -> LimitCard {
    LimitCard {
        name: row.name.clone(),
        active: row.active,
        needs_login: row.needs_login,
        lead: lead_bar(&row.limits, now).map(|bar| LeadBar {
            label: bar.label.clone(),
            percent: whole_percent(bar.percent),
            reset: bar.reset.clone(),
        }),
    }
}
