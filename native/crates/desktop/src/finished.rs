//! The pure rule for keeping a quiet, completed session in Finished.

use dawsha_devops::watch::WatchState;
use std::time::Duration;

/// A session must stay quiet this long before it belongs in Finished.
pub const QUIET_FOR: Duration = Duration::from_secs(60 * 60);

/// How long an ended pull request has been over, when its provider supplied a valid time.
pub fn pull_over_for(pull: &WatchState, now: chrono::DateTime<chrono::Utc>) -> Option<Duration> {
    let closed = chrono::DateTime::parse_from_rfc3339(pull.closed_at.as_deref()?).ok()?;
    now.signed_duration_since(closed).to_std().ok()
}

/// Facts the Finished rule needs from the current session and pull request snapshot.
#[derive(Clone, Copy, Debug)]
pub struct FinishedFacts<'a> {
    pub pull_request: Option<&'a WatchState>,
    pub idle: bool,
    pub waiting_for_person: bool,
    pub queued: bool,
    pub keep_here: bool,
    pub quiet_for: Duration,
    /// Time since the provider marked the pull request complete, when known.
    pub pull_over_for: Option<Duration>,
}

/// Whether a session has a finished pull request and has stayed quiet for an hour.
pub fn belongs(facts: FinishedFacts<'_>) -> bool {
    let Some(pull) = facts.pull_request else {
        return false;
    };
    let ended = matches!(
        pull.phase.as_str(),
        "merged" | "closed" | "completed" | "abandoned"
    );
    ended
        && facts
            .pull_over_for
            .is_none_or(|elapsed| elapsed >= QUIET_FOR)
        && facts.idle
        && !facts.waiting_for_person
        && !facts.queued
        && !facts.keep_here
        && facts.quiet_for >= QUIET_FOR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_every_quiet_finished_condition() {
        let pull = WatchState {
            provider: None,
            pipeline: None,
            number: 1,
            title: String::new(),
            url: String::new(),
            closed_at: None,
            state: "MERGED".into(),
            is_draft: false,
            head_sha: String::new(),
            head_ref: String::new(),
            base_ref: String::new(),
            merge_state: String::new(),
            review_decision: String::new(),
            phase: "merged".into(),
            failed: Vec::new(),
            failed_count: 0,
            pending: 0,
            passed: 0,
        };
        let facts = FinishedFacts {
            pull_request: Some(&pull),
            idle: true,
            waiting_for_person: false,
            queued: false,
            keep_here: false,
            quiet_for: QUIET_FOR,
            pull_over_for: Some(QUIET_FOR),
        };
        assert!(belongs(facts));
        assert!(!belongs(FinishedFacts {
            queued: true,
            ..facts
        }));
        assert!(!belongs(FinishedFacts {
            quiet_for: Duration::ZERO,
            ..facts
        }));
        assert!(!belongs(FinishedFacts {
            pull_over_for: Some(Duration::ZERO),
            ..facts
        }));
        let mut closed = pull.clone();
        closed.closed_at = Some("2026-12-31T10:00:00Z".into());
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-31T11:00:00Z")
            .expect("time")
            .with_timezone(&chrono::Utc);
        assert_eq!(pull_over_for(&closed, now), Some(QUIET_FOR));
        for phase in ["completed", "abandoned"] {
            let mut azure = pull.clone();
            azure.phase = phase.into();
            assert!(belongs(FinishedFacts {
                pull_request: Some(&azure),
                ..facts
            }));
        }
    }
}
