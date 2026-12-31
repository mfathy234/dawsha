//! Keeps the sidebar's Finished group in step with the sessions and their pull requests.

use super::{sidebar, App};
use crate::finished::{self, FinishedFacts};
use crate::frame::model::State;
use std::collections::HashSet;
use std::time::Instant;

/// Rechecks finished sessions at the sidebar's five-second pace.
pub fn tick(app: &mut App, now: Instant) {
    if !app.settings.tidy_finished_sessions {
        app.sidebar.finished.clear();
        return;
    }
    let now_utc = chrono::Utc::now();
    let mut belongs = HashSet::new();
    for pane in &app.panes {
        let id = pane.snapshot.session.0;
        let key = super::pr_watch::key_of(pane.snapshot.session);
        let pull_request = app.pr_watch.states.get(&key);
        let quiet_for = app
            .sidebar
            .clocks
            .get(&id)
            .filter(|clock| clock.state == State::Idle)
            .map_or(std::time::Duration::ZERO, |clock| {
                now.saturating_duration_since(clock.since)
            });
        let waiting_for_person = super::pr_watch::asks_now(pane);
        let queued = app
            .chat
            .compose
            .pending
            .iter()
            .any(|pending| pending.session == pane.snapshot.session);
        let facts = FinishedFacts {
            pull_request,
            idle: sidebar::pane_state(pane) == State::Idle,
            waiting_for_person,
            queued,
            keep_here: pane.mine.keep_here || pane.mine.starred || pane.mine.snooze.is_some(),
            quiet_for,
            pull_over_for: pull_request.and_then(|pull| finished::pull_over_for(pull, now_utc)),
        };
        if finished::belongs(facts) {
            belongs.insert(id);
        }
    }
    app.sidebar.finished = next_finished(
        &app.sidebar.finished,
        &belongs,
        app.settings.tidy_finished_sessions,
        app.sidebar.over,
    );
}

fn next_finished(
    current: &HashSet<u64>,
    eligible: &HashSet<u64>,
    enabled: bool,
    pointer_over: bool,
) -> HashSet<u64> {
    if !enabled {
        return HashSet::new();
    }
    let mut next: HashSet<u64> = current.intersection(eligible).copied().collect();
    if !pointer_over {
        next.extend(eligible.iter().copied());
    }
    next
}

#[cfg(test)]
mod tests {
    use super::next_finished;
    use std::collections::HashSet;

    #[test]
    fn pointer_holds_new_moves_and_disabled_setting_clears_them() {
        let current = HashSet::from([1, 2]);
        let eligible = HashSet::from([1, 3]);
        assert_eq!(
            next_finished(&current, &eligible, true, true),
            HashSet::from([1])
        );
        assert_eq!(
            next_finished(&current, &eligible, true, false),
            HashSet::from([1, 3])
        );
        assert!(next_finished(&current, &eligible, false, true).is_empty());
    }
}
