//! The words of the import preview.

use crate::settings::{self, Settings};
use serde_json::{json, Value};

pub(super) fn preview_lines(
    current: &Settings,
    incoming: &Settings,
    changed: &[String],
) -> Result<Vec<String>, String> {
    let before: Value = serde_json::from_str(&settings::to_json(current))
        .map_err(|_| "The current settings could not be compared.".to_string())?;
    let after: Value = serde_json::from_str(&settings::to_json(incoming))
        .map_err(|_| "The imported settings could not be compared.".to_string())?;
    let mut lines = Vec::new();
    for key in changed.iter().filter(|key| *key != "agentStatus") {
        let label = setting_label(key);
        let whole = |value: Option<&Value>| value.is_some_and(|v| v.is_object() || v.is_array());
        lines.push(if whole(before.get(key)) || whole(after.get(key)) {
            format!("{label}: from the file")
        } else {
            format!(
                "{label}: {} → {}",
                plain_value(before.get(key)),
                plain_value(after.get(key))
            )
        });
    }
    if changed.iter().any(|key| key == "agentStatus") {
        lines.extend(agent_lines(&before["agentStatus"], &after["agentStatus"]));
    }
    Ok(lines)
}

/// One line per agent control switch that changes.
fn agent_lines(before: &Value, after: &Value) -> Vec<String> {
    let word = |value: &Value| if value == &json!(true) { "On" } else { "Off" };
    [
        ("agentControl", "Agent control"),
        ("agentControlClaude", "Claude may control Dawsha"),
        ("agentControlCodex", "Codex may control Dawsha"),
        ("agentControlAgy", "Antigravity may control Dawsha"),
        ("agentControlAskOpen", "Ask before an agent opens a pane"),
        (
            "agentControlAskPrompt",
            "Ask before an agent types into another",
        ),
    ]
    .iter()
    .filter(|(key, _)| before[*key] != after[*key])
    .map(|(key, label)| format!("{label}: {} → {}", word(&before[*key]), word(&after[*key])))
    .collect()
}

fn setting_label(key: &str) -> &str {
    match key {
        "savedPrompts" => "Saved prompts",
        "highlights" => "Highlight rules",
        "homeLayout" => "Home cards",
        "accounts" => "Account switching",
        "warnUsageLimits" => "Usage limit warnings",
        "fontLigatures" => "Font ligatures",
        "terminalSpacing" => "Terminal spacing",
        "limitLineLength" => "Limit line length in full screen",
        "showTerminalImages" => "Images in the terminal",
        "readingOnScroll" => "Reading view on scroll",
        "autoUpdateCheck" => "Update checks",
        "notifyTodoDone" => "To-do list done",
        "notifyTodoStuck" => "To-do step looks stuck",
        "sessionsLayout" => "Sessions view",
        "gridStyle" => "Sessions grid",
        "focusMovesSelected" => "Selected session takes the large spot",
        "dimOtherPanes" => "Dim others",
        "sidePanel" => "Side panel",
        "sidebarSort" => "Sidebar order",
        "sidebarHideEmpty" => "Hide empty projects",
        "sidebarCollapsed" => "Folded sidebar",
        "colorSessionsByTag" => "Tag colours",
        "warnSharedFile" => "Two agents, one file",
        "fontSize" => "Terminal font size",
        "uiFont" => "Interface font",
        "codeFont" => "Code font",
        "arabicFont" => "Arabic font",
        "theme" => "Theme",
        "accent" => "Accent colour",
        "themeAccent" => "Accent swatch",
        "lantern" => "Lantern colours",
        "confirmClose" => "Confirm before closing sessions",
        "notifyNeeds" => "Notifications for sessions that need you",
        "notificationSound" => "Notification sound",
        "notifyLongCommands" => "Notifications for long shell commands",
        "catchUp" => "Catch-up after an absence",
        "startHidden" => {
            crate::system_words::on("Start hidden in the tray", "Start hidden in the menu bar")
        }
        "clipboardHistory" => "Clipboard history",
        "recordSessions" => "Record sessions",
        "recordDay" => "Record your day",
        "chatSearch" => "Search your chats",
        "companionEnabled" => "Companion",
        "companion" => "Companion look and behaviour",
        "newsShow" => "Tell me when something finishes",
        "newsWhere" => "Where the companion's news shows",
        "workshopView" => "Workshop view",
        "workshopLook" => "Workshop look",
        "workshopScenery" => "Workshop scenery",
        "workshopLight" => "Workshop light",
        "showAllPorts" => "Show system and background ports",
        "boardFilters" => "Board filters",
        "miniFolded" => "Fold Mini",
        "miniCompact" => "Compact Mini rows",
        "miniIdleOpen" => "Show idle sessions in Mini",
        "keybindings" => "Keyboard shortcuts",
        "paletteShortcut" => "Command palette shortcut",
        "appearance" => "Appearance",
        "hiddenPages" => "Pages hidden from the bar",
        "showRecap" => "Session recap",
        "keepAwake" => crate::system_words::on(
            "Keep the PC awake while agents work",
            "Keep the Mac awake while agents work",
        ),
        "liveActivityMotion" => "Live activity motion",
        "reduceMotion" => "Reduce motion",
        "shellDrawerHeight" => "Shell drawer height",
        _ => "Setting",
    }
}

fn plain_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "not set".into(),
        Some(Value::Bool(true)) => "On".into(),
        Some(Value::Bool(false)) => "Off".into(),
        Some(Value::String(text)) => format!("“{text}”"),
        Some(other) => other.to_string(),
    }
}
