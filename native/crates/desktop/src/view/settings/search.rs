//! "Find in Settings": which sections hold the words typed.

use crate::app::SettingsSection;

/// A section's title and sentence.
pub(super) fn heading(section: SettingsSection) -> (&'static str, &'static str) {
    match section {
        SettingsSection::General => ("General", "Keyboard shortcut, sidebar, recordings and setup."),
        SettingsSection::Shortcuts => (
            "Keyboard shortcuts",
            "Choose a shortcut, then press a key combination. Esc cancels, Backspace removes it.",
        ),
        SettingsSection::Appearance => ("Appearance", "How Dawsha looks. Changes apply at once."),
        SettingsSection::Notifications => (
            "Notifications",
            "What Dawsha shows and tells you while sessions run.",
        ),
        SettingsSection::Agents => ("Agents", "How new sessions start for each agent."),
        SettingsSection::AgentStatus => (
            "Agent status",
            "Recognise activity and approvals, protect sends and recover layouts.",
        ),
        SettingsSection::Http => (
            "HTTP",
            "Agent access, history and cookies for the HTTP workspace.",
        ),
        SettingsSection::Accounts => (
            "Accounts",
            "Claude logins Dawsha can switch between. Stored encrypted on this computer.",
        ),
        SettingsSection::ConnectedAccounts => (
            "Connected accounts",
            "Connect GitHub and Azure DevOps and choose which projects appear on the Board.",
        ),
        SettingsSection::Mcp => ("MCP", "The MCP servers each agent is set up with."),
        SettingsSection::ClaudeFeatures => (
            "Claude Code features",
            "Switches for Claude Code that its settings file does not document. Changes apply to new Claude sessions, not ones already open.",
        ),
        SettingsSection::ProjectSetup => (
            "Project setup",
            "Project folders, worktrees and first-run commands.",
        ),
        SettingsSection::Instructions => (
            "Instructions",
            "Project instruction files and their editor.",
        ),
        SettingsSection::Import => ("Import", "Bring settings from another Dawsha installation."),
        SettingsSection::RemoteAccess => (
            "Remote access",
            "Reach this Dawsha installation from your own devices.",
        ),
        SettingsSection::Updates => ("Updates", "Keep Dawsha current."),
        SettingsSection::About => ("About", "Version, links and where your data lives."),
    }
}

/// What each section holds, so a section is found by a row's words without drawing it.
fn index(section: SettingsSection) -> &'static str {
    use SettingsSection as S;
    match section {
        S::General => "Start Dawsha when you sign in Start hidden in the tray Command palette shortcut Sessions dim sessions you are not working in Ask before closing a running session Carry on after a usage limit continue Keep the PC awake while agents work sleep Sidebar start collapsed Clipboard history Shell Recordings record sessions open recordings folder delete Command line terminal PATH dawsha-native",
        S::Shortcuts => "keys keyboard palette restore defaults",
        S::Appearance => "Theme Desktop app style Frame Project icons in the folded sidebar size small medium large Window buttons Windows title bar minimize maximize close Accent Emerald Ember Layout when Dawsha opens Grid Board Side panel Companion puppy Pip cat Mishmish Nilo Pim Fen Dot Claude Codex Antigravity Mar3y Introduction Replay introduction Sessions grid Calm focus Mission control Large session Font size Interface font Code and terminal font Arabic font Background image dim blur",
        S::Notifications => "Session info live status line Notifications done or needs you Long shell commands Warn me before a usage limit Catch-up away Sound",
        S::Agents => "Claude Codex Antigravity installed versions update check Models on this PC local LM Studio Ollama address",
        S::AgentStatus => "Detection rules agent-rules.json Your layout keep snapshots restore an earlier layout Agents controlling Dawsha allowed agents ask before opens pane types skill",
        S::Http => "Agent access Off Ask for writes Ask for every request Never ask Trusted environments History size Body cap megabytes Clear history Clear cookies",
        S::Accounts => "Claude accounts switch login add save rename colour remove near a limit suggest automatically threshold 5-hour weekly open tabs",
        S::ConnectedAccounts => "GitHub Azure DevOps token projects Board refresh",
        S::Mcp => "MCP servers agent add edit remove",
        S::ClaudeFeatures => "to-do tools Task tools settings.json env",
        S::ProjectSetup => "worktree local files setup command",
        S::Instructions => "CLAUDE.md AGENTS.md instruction files",
        S::Import => "Import settings file Export settings preview projects preferences",
        S::RemoteAccess => "phone tunnel Cloudflare install pairing code QR link devices permissions commands questions messages sessions terminal output notifications alerts",
        S::Updates => "Current version status check now download install channel stable preview go back",
        S::About => "Version GitHub repository releases license data folder settings file",
    }
}

/// Whether every word of the query is in the text, in any order. An empty query matches.
pub(super) fn matches(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// Whether the section's own name or sentence matches, which shows all of its rows.
pub(super) fn heading_matches(query: &str, section: SettingsSection) -> bool {
    let (title, lede) = heading(section);
    !query.trim().is_empty() && matches(query, &format!("{title} {lede}"))
}

fn section_matches(query: &str, section: SettingsSection) -> bool {
    let (title, lede) = heading(section);
    matches(query, &format!("{title} {lede} {}", index(section)))
}

/// The sections the query finds, in menu order.
pub(super) fn sections(query: &str) -> Vec<SettingsSection> {
    SettingsSection::ALL
        .into_iter()
        .filter(|section| section_matches(query, *section))
        .collect()
}

/// The section to move to when the open one does not match the query.
pub fn first_match(query: &str, open: SettingsSection) -> Option<SettingsSection> {
    if query.trim().is_empty() || section_matches(query, open) {
        return None;
    }
    sections(query).first().copied()
}

/// The name shown for a section in the menu.
pub(super) fn name(section: SettingsSection) -> &'static str {
    heading(section).0
}
