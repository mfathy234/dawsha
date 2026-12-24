//! Installing and removing the status bridge in Claude Code's settings, after the user confirmed it.

use super::App;

const COMMAND_SHOWN: usize = 160;

/// Opens the question. Before an install it reads what the status line runs today; a settings file that
/// cannot be read is reported instead.
pub(super) fn ask_bridge(app: &mut App, action: crate::bridge::BridgeAction) {
    app.bridge_previous = None;
    if action == crate::bridge::BridgeAction::Install {
        if let Some(at) = crate::bridge::locations() {
            let preview = dawsha_status::bridge_preview(&at);
            if let Some(error) = preview.error {
                app.checks.bridge += 1;
                app.bridge = Some(dawsha_status::bridge_status(&at));
                app.status = error;
                return;
            }
            app.bridge_previous = preview.previous_command.map(|command| shown(&command));
        }
    }
    app.confirm_bridge = Some(action);
}

/// A command as the question names it: values that look like secrets are masked and a long one is cut.
fn shown(command: &str) -> String {
    let secret = |name: &str| {
        let name = name.to_ascii_lowercase();
        ["token", "key", "secret", "password", "pwd", "auth"]
            .iter()
            .any(|word| name.contains(word))
    };
    let mut hide_next = false;
    let words = command
        .split_whitespace()
        .map(|word| {
            if std::mem::take(&mut hide_next) {
                return "\u{2022}\u{2022}\u{2022}".to_string();
            }
            match word.split_once('=') {
                Some((name, _)) if secret(name) => format!("{name}=\u{2022}\u{2022}\u{2022}"),
                _ => {
                    hide_next = word.starts_with('-') && secret(word);
                    word.to_string()
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    crate::ui::shorten(&words, COMMAND_SHOWN).to_string()
}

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
    app.checks.bridge += 1;
    app.bridge = Some(dawsha_status::bridge_status(&at));
}
