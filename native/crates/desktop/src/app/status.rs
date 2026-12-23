//! Reads each agent pane's activity from its screen about once a second, for the waiting count.

use super::App;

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
    app.reduced_motion = dawsha_winsafe::reduced_motion();
    crate::ui::motion::set_reduced(app.reduced_motion);
    crate::ui::focus::set_high_contrast(dawsha_winsafe::high_contrast());
    let rules = app.agent_settings.rules.clone();
    for pane in &mut app.panes {
        pane.activity = crate::pane::read_activity(pane, &rules);
    }
    super::highlights::scan(app);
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

/// How often the panes' activity is read from their screens.
pub const STATUS_SCAN_EVERY: std::time::Duration = std::time::Duration::from_secs(1);
