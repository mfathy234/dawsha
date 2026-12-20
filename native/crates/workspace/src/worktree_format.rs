//! Human-readable sizes and ages for the cleanup rows, and the rule for when to offer a cleanup.

use crate::worktree_health::CleanupCandidate;
use crate::worktree_plural::plural;

const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
const DAY_MS: i64 = 86_400_000;
/// More leftover worktrees than this make the app offer a cleanup.
pub const NUDGE_OVER: usize = 3;

/// "512 B", "214 MB", "1.5 GB"; a capped size gets a "+" because the real one is larger.
pub fn format_size(bytes: u64, capped: bool) -> String {
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let text = if unit == 0 || value >= 100.0 {
        format!("{:.0}", value.round())
    } else {
        format!("{value:.1}")
    };
    format!("{text} {}{}", UNITS[unit], if capped { "+" } else { "" })
}

/// "today", "1 day", "3 days", "3 months": the age of a folder at `now`, both in milliseconds.
pub fn format_age(created_at: i64, now: i64) -> String {
    let days =
        usize::try_from(now.saturating_sub(created_at).max(0) / DAY_MS).unwrap_or(usize::MAX);
    if days < 1 {
        return "today".to_string();
    }
    if days < 60 {
        return plural(days, "day", "days");
    }
    plural(days / 30, "month", "months")
}

/// "214 MB · 3 days", or "folder missing" when git remembers a folder that is gone.
pub fn candidate_detail(candidate: &CleanupCandidate, now: i64) -> String {
    if candidate.missing {
        return "folder missing".to_string();
    }
    format!(
        "{} · {}",
        format_size(candidate.size_bytes, candidate.size_capped),
        format_age(candidate.created_at, now)
    )
}

/// Whether to show the cleanup offer: only above the limit, and again only when more have piled up since the last offer.
pub fn should_offer_cleanup(count: usize, already_offered: usize) -> bool {
    count > NUDGE_OVER && count > already_offered
}

/// "<project> has 4 worktrees left from closed sessions."
pub fn nudge_text(project: &str, count: usize) -> String {
    format!("{project} has {count} worktrees left from closed sessions.")
}
