//! What the person chose for Remote access, under the names Electron saves. Phone permissions are
//! off until turned on.

use dawsha_remote::Capabilities;
use serde_json::{json, Value};

/// Phone permissions and alerts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteSettings {
    /// What paired phones may do.
    pub capabilities: Capabilities,
    /// Say so on this computer when the public address changes.
    pub notify_link_change: bool,
    /// Let the phone page raise a notification for a waiting prompt.
    pub approvals_notify: bool,
    /// Only when the computer has been idle.
    pub approvals_only_when_away: bool,
    /// How long idle counts as away, 1 to 60 minutes.
    pub approvals_away_minutes: u8,
    /// Let a phone allow edits to CI and config files.
    pub approvals_allow_config_edits: bool,
}

impl Default for RemoteSettings {
    fn default() -> Self {
        Self {
            capabilities: Capabilities::default(),
            notify_link_change: true,
            approvals_notify: true,
            approvals_only_when_away: false,
            approvals_away_minutes: 3,
            approvals_allow_config_edits: false,
        }
    }
}

impl RemoteSettings {
    pub(crate) fn to_json(self) -> Value {
        let may = self.capabilities;
        json!({
            "capabilities": {
                "commands": may.commands,
                "answers": may.answers,
                "messages": may.messages,
                "sessions": may.sessions,
                "fullOutput": may.full_output,
            },
            "notifyLinkChange": self.notify_link_change,
            "approvalsNotify": self.approvals_notify,
            "approvalsOnlyWhenAway": self.approvals_only_when_away,
            "approvalsAwayMinutes": self.approvals_away_minutes,
            "approvalsAllowConfigEdits": self.approvals_allow_config_edits,
        })
    }
}

/// Reads saved choices. Anything missing or of the wrong type keeps its default, so a damaged
/// file never turns a permission on.
pub(crate) fn parse(value: &Value, warnings: &mut Vec<String>) -> RemoteSettings {
    let defaults = RemoteSettings::default();
    if !value.is_object() {
        warnings.push("remoteAccess must be an object".into());
        return defaults;
    }
    let on = |name: &str| value["capabilities"][name].as_bool() == Some(true);
    let flag = |name: &str, fallback: bool| value[name].as_bool().unwrap_or(fallback);
    let minutes = value["approvalsAwayMinutes"]
        .as_u64()
        .and_then(|minutes| u8::try_from(minutes.clamp(1, 60)).ok())
        .unwrap_or(defaults.approvals_away_minutes);
    RemoteSettings {
        capabilities: Capabilities {
            commands: on("commands"),
            answers: on("answers"),
            messages: on("messages"),
            sessions: on("sessions"),
            full_output: on("fullOutput"),
        },
        notify_link_change: flag("notifyLinkChange", defaults.notify_link_change),
        approvals_notify: flag("approvalsNotify", defaults.approvals_notify),
        approvals_only_when_away: flag("approvalsOnlyWhenAway", false),
        approvals_away_minutes: minutes,
        approvals_allow_config_edits: flag("approvalsAllowConfigEdits", false),
    }
}
