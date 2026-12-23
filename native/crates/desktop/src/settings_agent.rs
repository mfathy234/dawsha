//! The settings of agent control and Mission access, under the names Dawsha 1 saves them with.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// The "Agents controlling Dawsha" switches. Control is off unless turned on; everything under it is on unless turned off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentStatus {
    pub control: bool,
    pub claude: bool,
    pub codex: bool,
    pub agy: bool,
    pub ask_open: bool,
    pub ask_prompt: bool,
    /// Whether the open panes are saved every fifteen minutes (Dawsha 1's `layoutSnapshots`).
    pub layout_snapshots: bool,
    /// Whether a restored pane whose folder is gone stays, with a warning (Dawsha 1's `keepMissingFolders`).
    pub keep_missing_folders: bool,
    /// Say so when a phone's message does not start the agent (Dawsha 1's `promptStartNotice`).
    pub prompt_start_notice: bool,
}

impl Default for AgentStatus {
    fn default() -> Self {
        Self {
            control: false,
            claude: true,
            codex: true,
            agy: true,
            ask_open: true,
            ask_prompt: true,
            layout_snapshots: true,
            keep_missing_folders: true,
            prompt_start_notice: true,
        }
    }
}

/// Which pane opened another, kept so only the opener may close it, also after the window restarts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentOpened {
    pub by: String,
    pub agent: String,
    pub name: String,
}

pub(crate) fn parse_status(value: &Value) -> AgentStatus {
    let on = |key: &str| value.get(key).and_then(Value::as_bool) != Some(false);
    AgentStatus {
        control: value.get("agentControl").and_then(Value::as_bool) == Some(true),
        claude: on("agentControlClaude"),
        codex: on("agentControlCodex"),
        agy: on("agentControlAgy"),
        ask_open: on("agentControlAskOpen"),
        ask_prompt: on("agentControlAskPrompt"),
        layout_snapshots: on("layoutSnapshots"),
        keep_missing_folders: on("keepMissingFolders"),
        prompt_start_notice: on("promptStartNotice"),
    }
}

pub(crate) fn status_json(status: &AgentStatus) -> Value {
    json!({
        "promptStartNotice": status.prompt_start_notice,
        "agentControl": status.control,
        "agentControlClaude": status.claude,
        "agentControlCodex": status.codex,
        "agentControlAgy": status.agy,
        "agentControlAskOpen": status.ask_open,
        "agentControlAskPrompt": status.ask_prompt,
        "layoutSnapshots": status.layout_snapshots,
        "keepMissingFolders": status.keep_missing_folders
    })
}

pub(crate) fn parse_opened(entries: &Map<String, Value>) -> BTreeMap<String, AgentOpened> {
    entries
        .iter()
        .filter_map(|(key, raw)| {
            let text = |name: &str| raw.get(name).and_then(Value::as_str).map(str::to_string);
            let opened = AgentOpened {
                by: text("by")?,
                agent: text("agent")?,
                name: text("name")?,
            };
            Some((key.clone(), opened))
        })
        .collect()
}

pub(crate) fn opened_json(entries: &BTreeMap<String, AgentOpened>) -> Value {
    entries
        .iter()
        .map(|(key, o)| {
            let value = json!({ "by": o.by, "agent": o.agent, "name": o.name });
            (key.clone(), value)
        })
        .collect::<Map<String, Value>>()
        .into()
}
