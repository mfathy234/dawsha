//! Settings > Notifications.

use super::{highlights, toggle, Block, Item};
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::bridge::BridgeAction;
use crate::ui::Look;

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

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
    let mut items = vec![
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
            "To-do list done",
            Some(
                "Notify when every step of a to-do list is done, unless you are looking at that session."
                    .into(),
            ),
            s.notify_todo_done,
            notify.then_some(send(SettingsMsg::TodoDone(!s.notify_todo_done))),
        ),
        toggle(
            look,
            "To-do step stuck",
            Some(
                "Notify once when a working session has had one step in progress for 10 minutes with no activity in its log."
                    .into(),
            ),
            s.notify_todo_stuck,
            notify.then_some(send(SettingsMsg::TodoStuck(!s.notify_todo_stuck))),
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
                "After 20 minutes away, a card on Home lists what needs you, what went wrong and what got done."
                    .into(),
            ),
            s.home_layout.has("away"),
            Some(Msg::SetCatchUp(!s.home_layout.has("away"))),
        ),
        toggle(
            look,
            "Watch pull requests",
            Some(
                "Check GitHub for the pull request of each session and show its status. Off means no gh calls, no status chip and no pull request notifications."
                    .into(),
            ),
            s.watch_pull_requests,
            Some(send(SettingsMsg::WatchPulls(!s.watch_pull_requests))),
        ),
        toggle(
            look,
            "Sound",
            Some("Play a sound with each notification.".into()),
            s.notification_sound,
            notify.then_some(Msg::SetNotificationSound(!s.notification_sound)),
        ),
    ];
    items.extend(highlights::rows(app, look));
    vec![Block::Panel(items)]
}
