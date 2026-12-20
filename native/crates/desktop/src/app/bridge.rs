//! Installing and removing the status bridge in Claude Code's settings, after the user confirmed it.

use super::App;

/// Runs the bridge change the user confirmed, then reads the bridge state again.
pub(super) fn confirm_bridge(app: &mut App) {
    let Some(action) = app.confirm_bridge.take() else {
        return;
    };
    let Some(at) = crate::bridge::locations() else {
        app.status = "Could not find the Claude Code settings folder.".into();
        return;
    };
    let result = match action {
        crate::bridge::BridgeAction::Install => dawsha_status::install_bridge(&at),
        crate::bridge::BridgeAction::Remove => dawsha_status::uninstall_bridge(&at),
    };
    app.status = match result {
        dawsha_status::BridgeResult::Ok { note } => note.unwrap_or_default(),
        dawsha_status::BridgeResult::Err { error } => error,
    };
    app.bridge = Some(dawsha_status::bridge_status(&at));
}
