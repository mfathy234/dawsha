//! Home's limits widget: one card per saved account, then one per agent whose limits are known (Codex, Antigravity), each leading
//! with the limit window closest to its cap. Pure, so the bar values are tested without a window. Only names and percentages
//! leave this module; no login or organization id does.

use crate::accounts_view::{limit_bar, AccountRow, AccountsView, LimitBar};
use dawsha_accounts::LimitEntry;
use dawsha_agents::other_limits::KnownLimits;

/// Readings older than this are stale, as the Electron app treats them.
pub const STALE_AFTER_MS: i64 = 30 * 60_000;

/// One account's card: its name, whether Claude Code is signed in with it, the window it leads with, and whether its reading is stale.
#[derive(Clone, Debug, PartialEq)]
pub struct LimitCard {
    pub name: String,
    pub active: bool,
    pub needs_login: bool,
    pub stale: bool,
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

/// The cards for Codex and Antigravity, in that order. An agent gets a card only when it has a reading with windows, as in Electron.
pub fn agent_cards(known: Option<&KnownLimits>, now: i64) -> Vec<LimitCard> {
    let Some(known) = known else {
        return Vec::new();
    };
    [
        ("Codex", known.codex.as_ref()),
        ("Antigravity", known.agy.as_ref()),
    ]
    .into_iter()
    .filter_map(|(name, entry)| agent_card(name, entry?, now))
    .collect()
}

fn agent_card(name: &str, entry: &LimitEntry, now: i64) -> Option<LimitCard> {
    if entry.windows.is_empty() {
        return None;
    }
    let bars: Vec<LimitBar> = entry
        .windows
        .iter()
        .map(|window| limit_bar(window, now))
        .collect();
    Some(LimitCard {
        name: name.to_string(),
        active: false,
        needs_login: false,
        stale: is_stale(entry, now),
        lead: lead_card_bar(&bars, now),
    })
}

/// Old by the clock, or every window with a known reset has already reset, so the percentages no longer describe now.
pub fn is_stale(entry: &LimitEntry, now: i64) -> bool {
    if now - entry.at > STALE_AFTER_MS {
        return true;
    }
    let resets: Vec<i64> = entry.windows.iter().filter_map(|w| w.resets_at).collect();
    !resets.is_empty() && resets.iter().all(|at| *at <= now)
}

fn card(row: &AccountRow, now: i64) -> LimitCard {
    LimitCard {
        name: row.name.clone(),
        active: row.active,
        needs_login: row.needs_login,
        stale: false,
        lead: lead_card_bar(&row.limits, now),
    }
}

fn lead_card_bar(bars: &[LimitBar], now: i64) -> Option<LeadBar> {
    lead_bar(bars, now).map(|bar| LeadBar {
        label: bar.label.clone(),
        percent: whole_percent(bar.percent),
        reset: bar.reset.clone(),
    })
}

/// The agents' names on Home and their commands.
const AGENT_COMMANDS: [(&str, &str); 3] = [
    ("Claude Code", "claude"),
    ("Codex", "codex"),
    ("Antigravity", "agy"),
];

static INSTALLED: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();

/// Looks once for the agent commands in the folders of a PATH value.
pub fn remember_installed(path: &std::ffi::OsStr) {
    INSTALLED.get_or_init(|| {
        let folders: Vec<_> = std::env::split_paths(path).collect();
        AGENT_COMMANDS
            .iter()
            .filter(|(_, command)| {
                folders.iter().any(|folder| {
                    ["exe", "cmd"]
                        .iter()
                        .any(|kind| folder.join(format!("{command}.{kind}")).is_file())
                })
            })
            .map(|(name, _)| *name)
            .collect()
    });
}

/// The installed agents, once `remember_installed` has looked.
pub fn installed() -> Option<&'static [&'static str]> {
    INSTALLED.get().map(Vec::as_slice)
}

/// Adds a card without a reading for every installed agent that has none. A card that is not Codex's or
/// Antigravity's belongs to a Claude account.
pub fn with_installed(mut cards: Vec<LimitCard>, installed: &[&str]) -> Vec<LimitCard> {
    for (name, _) in AGENT_COMMANDS {
        let shown = if name == "Claude Code" {
            cards
                .iter()
                .any(|card| card.name != "Codex" && card.name != "Antigravity")
        } else {
            cards.iter().any(|card| card.name == name)
        };
        if !shown && installed.contains(&name) {
            cards.push(LimitCard {
                name: name.to_string(),
                active: false,
                needs_login: false,
                stale: false,
                lead: None,
            });
        }
    }
    cards
}
