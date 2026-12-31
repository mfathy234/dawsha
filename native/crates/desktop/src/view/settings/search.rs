//! "Find in Settings": which sections hold the words typed.

use crate::app::SettingsSection;
use crate::system_words::on;

/// A section's title and sentence.
pub(super) fn heading(section: SettingsSection) -> (&'static str, &'static str) {
    match section {
        SettingsSection::General => (
            "General",
            "Manage how Dawsha starts, runs in the background, and connects to local tools.",
        ),
        SettingsSection::Appearance => ("Appearance", "How Dawsha looks. Changes apply at once."),
        SettingsSection::Shortcuts => (
            "Keyboard shortcuts",
            on(
                "Choose a shortcut, then press a key combination. Esc cancels, Backspace removes it. Ctrl+Shift+P always opens the command palette.",
                "Choose a shortcut, then press a key combination. Esc cancels, Delete removes it. Cmd+Shift+P always opens the command palette.",
            ),
        ),
        SettingsSection::Notifications => (
            "Notifications",
            "What Dawsha shows and tells you while sessions run.",
        ),
        SettingsSection::Sessions => ("Sessions", "How sessions open, look and close."),
        SettingsSection::Terminal => ("Terminal", "The shell and how its output reads."),
        SettingsSection::History => (
            "History and recordings",
            on("What Dawsha keeps on this PC so you can find it again.", "What Dawsha keeps on this Mac so you can find it again."),
        ),
        SettingsSection::Agents => ("Agents", "How new sessions start for each agent."),
        SettingsSection::AgentStatus => (
            "Agent status",
            "How Dawsha tells what an agent is doing, and what agents may do with Dawsha.",
        ),
        SettingsSection::Accounts => (
            "Accounts",
            "Claude logins Dawsha can switch between. Stored encrypted on this computer.",
        ),
        SettingsSection::Mcp => ("MCP", "The MCP servers each agent is set up with."),
        SettingsSection::ClaudeFeatures => (
            "Claude Code features",
            "Switches for Claude Code that its settings file does not document.",
        ),
        SettingsSection::Instructions => (
            "Instructions",
            "Project instruction files and their editor.",
        ),
        SettingsSection::ProjectSetup => (
            "Project setup",
            "Project folders, worktrees and first-run commands.",
        ),
        SettingsSection::ConnectedAccounts => (
            "Connected accounts",
            "Connect GitHub and Azure DevOps and choose which projects appear on the Board.",
        ),
        SettingsSection::Http => (
            "HTTP",
            "Agent access, history and cookies for the HTTP workspace.",
        ),
        SettingsSection::RemoteAccess => (
            "Remote access",
            "Reach this Dawsha installation from your own devices.",
        ),
        SettingsSection::Import => ("Import", "Bring settings from another Dawsha installation."),
        SettingsSection::Updates => ("Updates", "Keep Dawsha current."),
        SettingsSection::About => ("About", "Version, links and where your data lives."),
    }
}

/// What each section holds, so a section is found by a row's words without drawing it.
fn index(section: SettingsSection) -> &'static str {
    use SettingsSection as S;
    match section {
        S::General => "Startup & background Window close behavior behaviour When I close the window closing quit tray Launch at startup Start Dawsha when you sign in Start hidden in the tray Show mini window minimized Prevent sleep during agent activity Keep the PC awake while agents work Snap a window window picture screenshot shortcut Developer tools Terminal command dawsha-native command in terminals command line PATH PlantUML path jar browse Java Show system ports Dev ports services background Help Getting started setup guide",
        S::Appearance => "Theme Lantern family Harbor Hearth Aurora Blossom Eclipse Reef Dusk Glacier Fold Crystal Notebook Chalkboard Cork board Front page newspaper Pixel console Dark Light Glass Frame Spiral binding Handwriting Lettering neat round printed Terminal paper lined handwritten Main colour Second colour Other themes Reset theme Tone warm cool Accent Emerald Ember Window Desktop app style classic Panes quiet Frame top bar Project icons in the folded sidebar size small medium large Sidebar start collapsed Window buttons in Dawsha's bar Windows title bar minimize maximize close Fonts Font size Interface font Code and terminal font Arabic font Preview fonts Reset fonts Background image Show image behind terminals Image file dim blur Motion Reduce motion animation Companion puppy Pip cat Mishmish Nilo Pim Fen Dot Claude Codex Antigravity Mar3y second companion together love bicker fight Tell me when something finishes everything needs me or all done Where top bar Customize Introduction Replay introduction Workshop View 3D Flat Look Scenery Light Today's Night market Space station Beach hut Tree house Old library White office people City Snowy hills Desert Sea Space Automatic Day Night Pages in the bar Show every page hidden Home Board Sessions Workshop Orchestrator Notes Missions Files Work Skills MCP HTTP Tools Services What is slow",
        S::Shortcuts => "keys keyboard command palette shortcut restore reset defaults",
        S::Notifications => "Session details Session info live status line Watch pull requests GitHub Alerts Notifications done or needs you Long shell commands To-do list done To-do step stuck Sound Limits and catch-up Warn me before a usage limit Catch-up away Highlight rules Highlight lines error warning success highlight preview new rule pattern Rule color Regex When a line matches Defaults",
        S::Sessions => "Opening Open sessions as terminal chat New chat in the New session menu Layout when Dawsha opens Grid Board Side panel Sessions grid Calm focus Mission control Large session Look Dim other sessions you are not working in Tag colours Tidy finished sessions pull request merged closed hour Finished sidebar Nothing is deleted Recap In this chat Live activity Compact rows density Safety Ask before closing a running session Carry on after a usage limit continue Two agents, one file same lines conflict Layout recovery Your layout Keep panes whose folder is gone Keep layout snapshots Earlier layouts restore an earlier layout Your day Record your day Delete the record Play the day Saved prompts",
        S::Terminal => "Shell PowerShell Shell drawer height Reading Spacing rows Compact Normal Roomy Limit line length Reading view Show images in the terminal Font ligatures",
        S::History => "Search and clipboard Search your chats Clipboard history Recordings Record sessions Keep recordings for days Maximum total size Saved recordings open recordings folder delete",
        S::Agents => "Full access Claude Codex Antigravity approval prompts Tools Path to agy Orchestrator Versions installed versions Installs update check Models on this PC local servers LM Studio Ollama address Session presets",
        S::AgentStatus => "Detection rules file agent-rules.json Rules file Agents controlling Dawsha Let agents control Dawsha allowed agents ask before opens pane types skill",
        S::Accounts => "Claude accounts switch login add save rename colour remove New sessions New Claude sessions Use the main account Ask which account Switching When an account nears its limit suggest automatically At threshold Watch 5-hour weekly Move to Open Claude tabs on a switch Fetch limits for every account Account switcher on the main screen",
        S::Mcp => "MCP servers agent add edit remove",
        S::ClaudeFeatures => "Switches To-do tools Task tools settings.json env",
        S::Instructions => "CLAUDE.md AGENTS.md instruction files",
        S::ProjectSetup => "worktree local files setup command",
        S::ConnectedAccounts => "GitHub Azure DevOps token projects Board refresh",
        S::Http => "Agent access Off Ask for writes Ask for every request Never ask Trusted environments Storage History size Body cap megabytes Clear history Cookies Clear cookies",
        S::RemoteAccess => "phone tunnel Cloudflare install pairing code QR link devices permissions commands questions messages sessions terminal output notifications alerts",
        S::Import => "Dawsha 1 Bring everything over from Dawsha 1 Remove Dawsha 1 Another PC Settings file Import settings file Export settings preview projects preferences",
        S::Updates => "Version Current version Status check now download install go back to stable What's new Checking Update channel stable preview Automatic checks",
        S::About => "Dawsha Version Platform Links GitHub repository releases license Your data Data folder Settings file Usage history",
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

/// The words a Mac shows instead of the ones in [`index`].
fn mac_index(section: SettingsSection) -> &'static str {
    match section {
        SettingsSection::General => on("", "Open at login Dock Keep the Mac awake"),
        SettingsSection::Terminal => on("", "login shell zsh"),
        SettingsSection::Agents => on("", "Models on this Mac"),
        SettingsSection::Import => on("", "Another Mac"),
        _ => "",
    }
}

/// Whether the section's own name or sentence matches, which shows all of its rows.
pub(super) fn heading_matches(query: &str, section: SettingsSection) -> bool {
    let (title, lede) = heading(section);
    !query.trim().is_empty() && matches(query, &format!("{title} {lede}"))
}

fn section_matches(query: &str, section: SettingsSection) -> bool {
    let (title, lede) = heading(section);
    let more = mac_index(section);
    matches(query, &format!("{title} {lede} {} {more}", index(section)))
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
