//! The commands that exist whatever is open, in Dawsha 1's order with its ids, titles,
//! words and keys. Commands whose feature the native window lacks are not here.

use crate::system_words::on;

/// One command of the table.
#[derive(Debug, Clone, Copy)]
pub struct Def {
    /// Dawsha 1's id.
    pub id: &'static str,
    /// The words on its row.
    pub title: &'static str,
    /// Extra words that find it.
    pub keywords: &'static str,
    /// Its default keys.
    pub keys: &'static [&'static str],
    /// Its keys count only in the Sessions layouts.
    pub scope_grid: bool,
    /// Listed only once something is typed.
    pub search_only: bool,
}

const fn def(
    id: &'static str,
    title: &'static str,
    keywords: &'static str,
    keys: &'static [&'static str],
) -> Def {
    Def {
        id,
        title,
        keywords,
        keys,
        scope_grid: false,
        search_only: false,
    }
}

const fn grid(mut base: Def) -> Def {
    base.scope_grid = true;
    base
}

const fn searched(mut base: Def) -> Def {
    base.search_only = true;
    base
}

const fn focus(id: &'static str, title: &'static str, keys: &'static [&'static str]) -> Def {
    searched(grid(def(id, title, "", keys)))
}

/// The Mac's own key and then the one every system has; elsewhere only the latter.
const fn mac_first(keys: &'static [&'static str; 2]) -> &'static [&'static str] {
    if cfg!(target_os = "macos") {
        keys
    } else {
        keys.split_at(1).1
    }
}

/// Every such command. On a Mac Command+F5 is VoiceOver, F11 shows the desktop and Option with an arrow moves by a word.
pub const DEFS: &[Def] = &[
    def("session.new", "New session", "", &["Ctrl+N"]),
    searched(def("session.new-other", "New session with the next agent", "", &["Ctrl+Shift+N"])),
    def("session.resume", "Resume a session", "", &["Ctrl+Shift+R"]),
    def("database.beside", "Database beside the terminals", "db sql table rows query pane side", &[]),
    def("replay.open", "Replay a session…", "recording recorded playback history terminal watch", &[]),
    def("day.play", "Play the day", "replay today yesterday earlier sessions 30 seconds timeline history office", &[]),
    def("layout.restore-earlier", "Restore an earlier layout", "layout history snapshot restore recover", &[]),
    def("layout.save", "Save current layout…", "layout workspace panes", &[]),
    def("layout.manage", "Show saved layouts", "layout rename delete", &[]),
    def(
        "session.broadcast",
        "Send to several sessions…",
        "broadcast message all idle sessions send many",
        &[],
    ),
    def(
        "compare.open",
        "Ask two agents",
        "compare worktree prompt claude codex",
        &["Ctrl+Shift+A"],
    ),
    grid(def("pane.maximize", "Maximize or restore the pane", "", &["Ctrl+Enter"])),
    grid(def("pane.next", "Focus the next pane", "", &["Ctrl+Tab", "Ctrl+Alt+ArrowRight"])),
    grid(def("pane.previous", "Focus the previous pane", "", &["Ctrl+Shift+Tab", "Ctrl+Alt+ArrowLeft"])),
    def("pane.next-attention", "Jump to the next pane that needs you", "waiting done permission attention next jump", &["Ctrl+Shift+J"]),
    focus("pane.focus-1", "Focus pane 1", &["Ctrl+1"]),
    focus("pane.focus-2", "Focus pane 2", &["Ctrl+2"]),
    focus("pane.focus-3", "Focus pane 3", &["Ctrl+3"]),
    focus("pane.focus-4", "Focus pane 4", &["Ctrl+4"]),
    focus("pane.focus-5", "Focus pane 5", &["Ctrl+5"]),
    focus("pane.focus-6", "Focus pane 6", &["Ctrl+6"]),
    focus("pane.focus-7", "Focus pane 7", &["Ctrl+7"]),
    focus("pane.focus-8", "Focus pane 8", &["Ctrl+8"]),
    focus("pane.focus-9", "Focus pane 9", &["Ctrl+9"]),
    def("tab.next", "Next tab in this pane", "terminal tabs switch", &["Ctrl+PageDown"]),
    def("tab.previous", "Previous tab in this pane", "terminal tabs switch", &["Ctrl+PageUp"]),
    grid(def("pane.move-left", "Move pane back one place", "reorder swap", &["Ctrl+Shift+Alt+ArrowLeft"])),
    grid(def("pane.move-right", "Move pane forward one place", "reorder swap", &["Ctrl+Shift+Alt+ArrowRight"])),
    grid(def("pane.move-first", "Move pane to the first place", "reorder", &["Ctrl+Shift+Alt+Home"])),
    grid(def("pane.move-last", "Move pane to the last place", "reorder", &["Ctrl+Shift+Alt+End"])),
    def("pane.find", "Find in the terminal (in Files: search files)", "search text output find in files", &["Ctrl+Shift+F"]),
    def(
        "relay.open",
        "New chat",
        "new chat model claude codex antigravity local",
        &["Ctrl+Shift+M"],
    ),
    def("pane.vscode", "Open in VS Code", "editor folder", &[]),
    def("pane.explorer", on("Open in Explorer", "Open in Finder"), "folder files", &[]),
    def("pane.terminal", "Open a terminal here", "shell tab", &[]),
    def("git.pull", "Pull", "git fast-forward update upstream", &[]),
    def("agents.pause-all", "Pause all working agents…", "interrupt stop escape everything halt", &["Ctrl+Shift+."]),
    def("pane.diff", "Show git diff", "changes", &[]),
    def("git.switch", "Switch branch…", "git checkout create branch", &[]),
    def("git.stash", "Stash changes", "git save uncommitted work", &[]),
    def("git.stash-pop", "Apply last stash", "git pop restore", &[]),
    def("git.fetch", "Fetch", "git prune remote ahead behind", &[]),
    def("pane.changes", "Show changes and commit", "git commit discard stage diff push", &["Ctrl+Shift+G"]),
    def("pane.inventory", "Show what this chat used", "inventory in this chat connectors mcp calls files read edited created skills todo to-do plan", &["Ctrl+Alt+I"]),
    def("pane.close", "Close the pane", "stop session", &[]),
    def("session.when-done", "When this session is done…", "rule checks tests commit after turn", &[]),
    def("view.sidebar", "Toggle the sidebar", "", &[]),
    def("files.goto", "Go to Everything…", "files search types symbols commands camel", &["Ctrl+T"]),
    def("files.gotoFiles", "Go to File…", "files search open name path", &["Ctrl+Shift+T"]),
    def("files.gotoSymbols", "Go to Symbol in Project…", "files search types classes methods members workspace", &["Ctrl+Alt+Shift+T"]),
    def("files.symbol", "Go to Symbol in this file…", "files outline method class function", &["Ctrl+Shift+O"]),
    def("files.line", "Go to Line…", "files goto number position", &["Ctrl+G"]),
    def("files.toSide", "Open to the side", "files split editor group", &["Ctrl+\\"]),
    def("files.closeTab", "Close file", "files tab close", &["Ctrl+W"]),
    def("files.explorer", "Show or hide the file explorer", "files tree side panel", &["Ctrl+Alt+E"]),
    def("files.inspector", "Show or hide the inspector", "files outline activity side panel", &["Ctrl+Alt+B"]),
    def("files.worktrees", "Show worktrees", "files checkouts branches", &["Ctrl+Alt+W"]),
    def("files.follow", "Follow the Agent", "files watch open edited live toggle", &[]),
    def("files.ask", "Ask an Agent About This Code…", "files send selection question symbol references", &[]),
    def("files.nextProblem", "Go to Next Problem", "files error warning diagnostic", &["F8"]),
    def("files.previousProblem", "Go to Previous Problem", "files error warning diagnostic", &["Shift+F8"]),
    def("files.nextChange", "Go to Next Change", "files git diff hunk", &["F7"]),
    def("files.previousChange", "Go to Previous Change", "files git diff hunk", &["Shift+F7"]),
    searched(def("terminal.reading", "Session summary: prompts, files changed, commands run", "summary session recap turns prompts files changed commands reading view", &["Ctrl+Alt+R"])),
    searched(def("terminal.reading-fold", "Reading view: fold long output", "scrollback blocks fold unfold read back long output commands", &["Ctrl+Alt+Shift+R"])),
    searched(def("terminal.outline", "Block outline: jump to a command or error", "blocks list prompts commands errors find jump", &["Ctrl+Shift+O"])),
    searched(def("terminal.previous-block", "Go to the previous block", "jump scroll command output tool", &["Alt+ArrowUp"])),
    searched(def("terminal.next-block", "Go to the next block", "jump scroll command output tool", &["Alt+ArrowDown"])),
    def("terminal.previous-prompt", "Go to the previous prompt", "jump scroll input history marker", &["Ctrl+ArrowUp"]),
    def("terminal.next-prompt", "Go to the next prompt", "jump scroll input history marker", &["Ctrl+ArrowDown"]),
    searched(def("terminal.copy-reply", "Copy the last reply", "clipboard answer output response", &["Ctrl+Alt+C"])),
    searched(def("terminal.copy-prompt", "Copy the prompt you are typing", "clipboard input draft current", &["Ctrl+Alt+P"])),
    grid(def("sidebar.filter", "Filter projects and sessions", "sidebar search find projects", &["Ctrl+Shift+O"])),
    def("view.files", "Open Files", "files tree editor code browse project explorer", &["Ctrl+Shift+E"]),
    def("files.branch", "Switch branch…", "files git branch switch checkout remote new", &[]),
    def("files.copyDiagram", "Copy diagram as SVG", "files diagram plantuml mermaid export clipboard svg", &[]),
    def("files.saveDiagram", "Save diagram as…", "files diagram plantuml mermaid export image png svg", &[]),
    def("files.definition", "Go to Definition", "files code jump declaration f12", &["F12"]),
    def("files.implementation", "Go to Implementation", "files code jump implements f12", &["Ctrl+F12"]),
    def("files.references", "Find All References", "files code usages peek f12", &["Shift+F12"]),
    def("files.back", "Go Back", "files code previous location history navigate", mac_first(&["Ctrl+Alt+ArrowLeft", "Alt+ArrowLeft"])),
    def("files.forward", "Go Forward", "files code next location history navigate", mac_first(&["Ctrl+Alt+ArrowRight", "Alt+ArrowRight"])),
    def("files.rename", "Rename Symbol…", "files code refactor name all files preview", &["F2"]),
    def("debug.run", "Run", "run start app without debugging", &[on("Ctrl+F5", "Alt+F5")]),
    def("debug.continue", "Continue", "debug continue resume", &["F5"]),
    def("debug.start", "Start debugging", "debug run attach f5", &["F5"]),
    def("debug.hot", "Run with Hot Reload", "hot reload watch dotnet", &[]),
    def("debug.stop", "Stop", "stop run debug end", &["Shift+F5"]),
    def("debug.restart", "Restart", "restart run debug", &["Ctrl+Shift+F5"]),
    def("debug.add-config", "Add configuration...", "run configuration custom command", &[]),
    def("debug.edit-config", "Edit configurations...", "run configuration edit override", &[]),
    def("debug.breakpoint", "Toggle breakpoint", "debug breakpoint line f9", &["F9"]),
    def("debug.pause", "Pause", "debug pause break", &["F6"]),
    def("debug.step-over", "Step over", "debug step next line", &["F10"]),
    def("debug.step-into", "Step into", "debug step into call", mac_first(&["Ctrl+F11", "F11"])),
    def("debug.step-out", "Step out", "debug step out return", mac_first(&["Ctrl+Shift+F11", "Shift+F11"])),
    def("files.replace", "Replace in Files…", "files code search replace across files preview", &["Ctrl+Shift+H"]),
    def("files.calls", "Call Hierarchy", "files code callers callees incoming outgoing", &["Ctrl+Shift+Alt+H"]),
    def("files.stale", "Show Callers the Agent Did Not Update", "files unupdated stale callers implementations changed find", &[]),
    def("view.agents", "Open Agent tools", "agents install update cli", &[]),
    def("view.missions", "Open Missions", "mission plan tasks workers review", &[]),
    def("view.mcp", "Open MCP servers", "mcp tools agents plan checks missions http", &[]),
    def("view.workshop", "Open the Workshop", "workshop 3d office walk game agents sessions desks", &[]),
    def("view.orchestrator", "Open the Orchestrator", "orchestrator inbox runs goal plan night break weeding factory", &[]),
    def("view.skills", "Open Skills", "installed export copy agent", &[]),
    def("view.projects", "Open Projects", "folders", &[]),
    def("view.inbox", "Open inbox", "inbox needs you unread done waiting answer reply sessions", &["Ctrl+I"]),
    def("tools.jwt", "JWT decoder", "tools token bearer signature", &[]),
    def("tools.json", "JSON tools", "format compare diff minify", &[]),
    def("tools.encrypt", "Encrypt and decrypt", "tools encryption hash keys crypto", &[]),
    def("tools.regex", "Regex tester", "tools regular expression pattern match replace", &[]),
    def("tools.diff", "Text diff", "tools compare texts lines changes", &[]),
    def("tools.converter", "Dev converter", "tools timestamp unix cron base64 url hex encode decode", &[]),
    def("http.open", "Open HTTP", "http requests postman api collections environments", &[]),
    def("http.new", "New HTTP request", "http request api send tab", &[]),
    def("http.paste", "Paste curl into HTTP", "http curl clipboard import request", &[]),
    def("view.usage", "Open Usage", "tokens cost limits history", &[]),
    def("view.settings", "Open Settings", "preferences options shortcut notifications updates changelog about", &["Ctrl+,"]),
    def(
        "timeline.search-all",
        "Search all session timelines…",
        "find prompts edits commands tests old closed past sessions history",
        &["Ctrl+Alt+F"],
    ),
    def(
        "view.toggleTagColors",
        "Toggle tag colours",
        "session tag bug feature colour color chip",
        &[],
    ),
    def(
        "view.brief",
        "Open the Board",
        "board reviews pull requests stories tasks work items sprint",
        &[],
    ),
    searched(def("app.whats-new", "Show what's new", "", &[])),
    def("view.board", "Switch to board view", "kanban columns layout", &["Ctrl+Shift+B"]),
    def("view.grid-layout", "Switch to grid view", "panes layout", &["Ctrl+Shift+B"]),
    def(
        "view.panel",
        "Switch to side panel view",
        "layout one session changes plan checks panel beside",
        &[],
    ),
    def(
        "view.toggleDim",
        "Toggle dimming of other sessions",
        "dim others focus calm idle sessions",
        &[],
    ),
    def(
        "view.gridFocus",
        "Sessions grid: calm focus",
        "grid layout focus one large pane siblings calm sessions",
        &[],
    ),
    def(
        "view.gridTiles",
        "Sessions grid: mission control",
        "grid layout tiles equal mission control sessions",
        &[],
    ),
    def(
        "session.timeline",
        "Show the session's Timeline",
        "history events prompts edits commands replay",
        &["Ctrl+Shift+T"],
    ),
    def("view.session-panel", "Show or hide the session panel", "context outputs files session panel side right dock", &["Ctrl+Alt+B"]),
    def("view.grid", "Open Sessions", "back to the grid terminals", &["Ctrl+Shift+S"]),
    def("view.work", "Open Work", "tickets today summary tasks", &["Ctrl+Shift+W"]),
    def("view.sessionSearch", "Search all sessions", "find past history prompts replies transcript timeline everywhere", &["Ctrl+Shift+H"]),
    def("view.quickopen", "Find a file…", "quick open ctrl p files search project fuzzy", &["Ctrl+P"]),
    def("view.home", "Open Home", "dashboard home brief today overview widgets todo", &[]),
    def("app.shortcuts", "Keyboard shortcuts", "keys hotkeys help bindings cheat sheet", &["Ctrl+/"]),
    def("app.theme", "Choose a theme", "colors background", &[]),
    def("app.updates", "Check for updates", "", &[]),
    searched(def("app.setup", "Open Getting started", "", &[])),
    def("view.mini", "Mini window", "float always on top sessions", &["Ctrl+Alt+M"]),
    def("project.cleanup-worktrees", "Clean up worktrees…", "worktree remove delete leftover closed sessions branches disk space", &[]),
    def("notifications.open", "Notifications", "history alerts toasts messages bell unread needs", &[]),
    def("settings.export", "Export settings…", "backup move save json", &[]),
    def("settings.import", "Import settings…", "restore move load json", &[]),
    def("clipboard.open", "Clipboard history", "copy paste clips pinned recent", &["Ctrl+Alt+V"]),
];
