//! Agent quota readings the store checks before it lets a worker start: what each provider last reported, and whether that reading is still fresh.

use std::collections::BTreeMap;

/// One limit window: how full it is and when it resets, in Unix milliseconds when the provider reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitWindow {
    pub key: String,
    pub label: String,
    pub percent: f64,
    pub resets_at: Option<i64>,
}

/// The windows a provider reported and when it reported them, in Unix milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitEntry {
    pub windows: Vec<LimitWindow>,
    pub at: i64,
}

/// The latest reading per provider id (`claude`, `codex`, `agy`).
pub type LimitStore = BTreeMap<String, LimitEntry>;

/// A reading older than this is stale whatever its windows say.
pub const STALE_MS: i64 = 30 * 60_000;

/// Whether a reading is stale by the clock, or every window with a known reset has already reset.
pub fn is_stale(entry: &LimitEntry, now: i64) -> bool {
    if now - entry.at > STALE_MS {
        return true;
    }
    let resets: Vec<i64> = entry.windows.iter().filter_map(|w| w.resets_at).collect();
    !resets.is_empty() && resets.iter().all(|&reset| reset <= now)
}

/// How much to trust a provider's reading right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitState {
    None,
    Fresh,
    Stale,
}

/// A provider's reading as the store sees it at a given moment.
#[derive(Debug, Clone, PartialEq)]
pub struct ProviderLimits {
    pub state: LimitState,
    pub windows: Vec<LimitWindow>,
    pub at: Option<i64>,
}

/// The reading for one provider at `now`; a provider with no reading is `None`.
pub fn provider_limits(store: &LimitStore, provider: &str, now: i64) -> ProviderLimits {
    match store.get(provider) {
        None => ProviderLimits {
            state: LimitState::None,
            windows: vec![],
            at: None,
        },
        Some(entry) => ProviderLimits {
            state: if is_stale(entry, now) {
                LimitState::Stale
            } else {
                LimitState::Fresh
            },
            windows: entry.windows.clone(),
            at: Some(entry.at),
        },
    }
}
