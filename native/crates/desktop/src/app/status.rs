//! Reads each agent pane's activity from its screen about once a second, for the waiting count.

use super::App;
use dawsha_status::rules::RuleState;

/// Works out whether to move things less, from the person's choice and Windows, for everything that reads it.
pub(super) fn apply_motion(app: &mut App) {
    let system = dawsha_winsafe::reduced_motion();
    app.reduced_motion = app.settings.more.reduce_motion.effective(system);
    crate::ui::motion::set_reduced(app.reduced_motion);
}

/// About once a second, reads each agent pane's activity from its screen and updates the
/// waiting count (and the tray tooltip when it changes).
pub fn scan_status(app: &mut App) {
    let due = app
        .last_status_scan
        .is_none_or(|t| t.elapsed() >= STATUS_SCAN_EVERY);
    if !due {
        return;
    }
    app.last_status_scan = Some(std::time::Instant::now());
    // Windows' animation setting can change while the app runs.
    apply_motion(app);
    crate::ui::focus::set_high_contrast(dawsha_winsafe::high_contrast());
    let rules = app.agent_settings.rules.clone();
    super::live_tail::ask(app);
    for pane in &mut app.panes {
        if super::live_tail::unknown(pane) {
            continue;
        }
        let read = crate::pane::read_activity(pane, &rules);
        let settled = settle(pane.activity, read, pane.activity_doubts);
        let doubted = settled != read;
        pane.activity_doubts = if doubted { pane.activity_doubts + 1 } else { 0 };
        pane.activity = settled;
    }
    if app.panes.iter().any(|pane| pane.activity_doubts > 0) {
        app.last_status_scan = std::time::Instant::now().checked_sub(STATUS_SCAN_EVERY - DOUBT);
    }
    super::highlights::scan(app);
    super::db::agents::mark_waiting(app);
    super::taskbar::note_waiting(app);
    let waiting = crate::pane::waiting_count(&app.panes);
    if waiting != app.waiting {
        app.waiting = waiting;
        #[cfg(windows)]
        crate::tray::set_waiting(waiting);
    }
    #[cfg(windows)]
    crate::tray::set_pip(
        crate::tray::pip_state(&app.panes, app.settings.companion),
        app.settings.accent,
        app.settings.pip.who,
    );
}

/// The looks that may miss a working agent's status line before it counts as stopped.
const DOUBTS: u8 = 2;

/// How soon a working agent that seems to have stopped is looked at again.
const DOUBT: std::time::Duration = std::time::Duration::from_millis(300);

/// What a pane does after `read`. One look can land while the agent redraws its status line, so a
/// working agent has stopped only when three looks in a row say so; a question counts at once.
fn settle(before: Option<RuleState>, read: Option<RuleState>, doubts: u8) -> Option<RuleState> {
    let stopped = matches!(read, None | Some(RuleState::Idle));
    if before == Some(RuleState::Working) && stopped && doubts < DOUBTS {
        return before;
    }
    read
}

/// How often the panes' activity is read from their screens.
pub const STATUS_SCAN_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

#[cfg(test)]
mod tests {
    use super::{settle, RuleState};

    #[test]
    fn one_half_drawn_screen_does_not_end_a_working_agent() {
        let (working, idle) = (Some(RuleState::Working), Some(RuleState::Idle));
        let blocked = Some(RuleState::Blocked);
        assert_eq!(settle(working, idle, 0), working);
        assert_eq!(settle(working, None, 1), working);
        assert_eq!(settle(working, idle, 2), idle);
        assert_eq!(settle(working, blocked, 0), blocked);
        assert_eq!(settle(blocked, idle, 0), idle);
    }
}
