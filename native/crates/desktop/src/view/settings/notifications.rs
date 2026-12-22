//! Settings > Notifications.

use super::{toggle, Block, Item};
use crate::app::{App, Msg};
use crate::bridge::BridgeAction;
use crate::ui::Look;

fn session_info<'a>(app: &App, look: &Look) -> Item<'a> {
    let base = "Adds a status line to ~/.claude/settings.json after you confirm. Turning it off restores the old one.";
    let (on, action, hint) = match &app.bridge {
        Some(bridge) if bridge.error.is_some() => (
            bridge.installed,
            None,
            bridge.error.clone().unwrap_or_default(),
        ),
        Some(bridge) => {
            let action = if bridge.installed {
                BridgeAction::Remove
            } else {
                BridgeAction::Install
            };
            (bridge.installed, Some(action), base.to_string())
        }
        None => (false, None, "Claude Code folder not found.".to_string()),
    };
    toggle(
        look,
        "Session info",
        Some(hint),
        on,
        action.map(Msg::AskBridge),
    )
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let s = &app.settings;
    let notify = s.notify_needs;
    let items = vec![
        session_info(app, look),
        toggle(
            look,
            "Notifications",
            Some("Tell me when a session is done or needs me.".into()),
            notify,
            Some(Msg::SetNotifyNeeds(!notify)),
        ),
        toggle(
            look,
            "Long shell commands",
            Some("After 30 seconds, notify if the shell is hidden or Dawsha is unfocused.".into()),
            s.notify_long_commands,
            notify.then_some(Msg::SetLongCommandNotifications(!s.notify_long_commands)),
        ),
        toggle(
            look,
            "Warn me before a usage limit",
            Some("Warn at 80% and 95% of Claude and Codex 5-hour and weekly limits.".into()),
            s.warn_usage_limits,
            Some(Msg::SetWarnUsageLimits(!s.warn_usage_limits)),
        ),
        toggle(
            look,
            "Catch-up",
            Some(
                "After 20 minutes away, list what needs you, what finished and what failed.".into(),
            ),
            s.catch_up,
            Some(Msg::SetCatchUp(!s.catch_up)),
        ),
        toggle(
            look,
            "Sound",
            Some("Play a sound with each notification.".into()),
            s.notification_sound,
            notify.then_some(Msg::SetNotificationSound(!s.notification_sound)),
        ),
    ];
    vec![Block::Panel(items)]
}
