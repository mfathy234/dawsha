//! When each command of the table can run, and the messages that run it.

use crate::app::chat_view::ChatViewMsg;
use crate::app::clips::{ClipsMsg, NotesMsg};
use crate::app::day::DayMsg;
use crate::app::files::breakpoints::BreakpointMsg;
use crate::app::files::editor_actions::EditorMsg;
use crate::app::files::preview::PreviewMsg;
use crate::app::layouts::LayoutMsg;
use crate::app::project_care::ProjectMsg;
use crate::app::sessions::SessionsMsg;
use crate::app::settings_screen::SettingsMsg;
use crate::app::settings_typed::MoreMsg;
use crate::app::sidebar::{self, SidebarMsg};
use crate::app::start_chat::ChatMsg;
use crate::app::start_flow::{PaneFolder, StartMsg};
use crate::app::start_new::NewMsg;
use crate::app::tabs::{Place, TabsMsg};
use crate::app::term_find::FindMsg;
use crate::app::term_tools::TermMsg;
use crate::app::tools::{ToolPage, ToolsMsg};
use crate::app::when_done::RuleMsg;
use crate::app::{App, Layout, Msg, PaneGitStatus, SettingsSection};
use crate::delivery_ui::DeliveryMsg;
use crate::files_shell::{FinderMode, FinderTab, ShellMsg};
use crate::files_ui::{FilesMode, FilesMsg, ScmAction, ScmQuickAction};
use crate::frame::model::State;
use crate::sessions_prefs::GridStyle;
use crate::updates::{UpdateMode, UpdateStatus};
use dawsha_core::ids::SessionId;
use dawsha_debug::model::{DebugControl, SessionState};
use dawsha_lsp::nav_client::NavQuery;
use dawsha_lsp::nav_extras::CallDirection;

fn session(app: &App) -> Option<u64> {
    app.panes.get(app.focused).map(|p| p.snapshot.session.0)
}

/// The folder of the focused pane, once the supervisor has reported it.
fn folder(app: &App) -> Option<&str> {
    let pane = app.panes.get(app.focused)?;
    pane.launch.as_ref().map(|launch| launch.cwd.as_str())
}

fn in_repository(app: &App) -> bool {
    folder(app).is_some_and(|f| {
        let root = app.pane_git_roots.get(f).map_or(f, |root| root);
        matches!(app.pane_git_status.get(root), Some(PaneGitStatus::Ready(_)))
    })
}

/// The next session after the focused one that waits for the user or finished unseen.
fn next_attention(app: &App) -> Option<u64> {
    let waiting = sidebar::sessions(app)
        .into_iter()
        .filter(|s| matches!(s.state, State::Needs | State::Done))
        .collect::<Vec<_>>();
    waiting
        .iter()
        .find(|s| s.pane > app.focused)
        .or_else(|| waiting.first())
        .map(|s| s.id)
}

fn pane_number(id: &str) -> Option<usize> {
    let number: usize = id.strip_prefix("pane.focus-")?.parse().ok()?;
    number.checked_sub(1)
}

/// Whether the command can do something now.
pub(super) fn enabled(app: &App, id: &str) -> bool {
    let has_pane = app.panes.get(app.focused).is_some();
    let files = app.layout == Layout::Files;
    if let Some(index) = pane_number(id) {
        return index < crate::app::tabs::fronts(app).len();
    }
    match id {
        "pane.maximize" | "pane.next" | "pane.previous" | "pane.inventory" | "pane.close"
        | "session.when-done" => has_pane,
        "tab.next" | "tab.previous" => crate::app::tabs::bar_height(app, app.focused) > 0.0,
        "pane.move-left" | "pane.move-right" | "pane.move-first" | "pane.move-last" => {
            crate::app::tabs::fronts(app).len() > 1
        }
        "pane.next-attention" => next_attention(app).is_some(),
        "pane.diff" | "pane.vscode" | "pane.explorer" | "pane.terminal" | "git.switch"
        | "git.stash" | "git.stash-pop" | "git.fetch" | "git.pull" => folder(app).is_some(),
        "pane.changes" => in_repository(app),
        "relay.open" => !sidebar::projects(app).is_empty(),
        "layout.save" => app.panes.iter().any(|pane| !pane.ended()),
        "layout.manage" => !app.sessions.layouts_open,
        "view.sidebar" => app.layout != Layout::Files,
        "files.back" | "files.forward" | "files.replace" => files,
        "files.goto" | "files.gotoFiles" | "files.gotoSymbols" | "files.explorer"
        | "files.inspector" | "files.worktrees" | "files.follow" => files,
        "files.symbol"
        | "files.line"
        | "files.toSide"
        | "files.closeTab"
        | "files.ask"
        | "files.nextProblem"
        | "files.previousProblem"
        | "files.nextChange"
        | "files.previousChange" => files && app.files.active.is_some(),
        "view.sessionSearch" => !files,
        _ if id.starts_with("debug.") => files && !app.show_settings && debug_enabled(app, id),
        "files.branch" | "files.stale" => files && app.files.folder.is_some(),
        "files.copyDiagram" | "files.saveDiagram" => {
            files
                && app.files.active_path().is_some_and(|path| {
                    app.files
                        .previews
                        .pages
                        .get(path)
                        .is_some_and(|page| !page.diagrams.is_empty())
                })
        }
        "files.definition"
        | "files.implementation"
        | "files.references"
        | "files.rename"
        | "files.calls" => files && app.files.active.is_some(),
        "http.new" | "http.paste" => app.http.workspace.is_some(),
        "view.grid-layout" => app.layout != Layout::Grid,
        "view.board" => app.layout != Layout::Board,
        "view.panel" => app.layout != Layout::Panel,
        "view.session-panel" => super::is_sessions(app.layout),
        "app.updates" => {
            app.update.mode != UpdateMode::Dev
                && !matches!(
                    app.update.status,
                    UpdateStatus::Checking | UpdateStatus::Downloading
                )
        }
        "project.cleanup-worktrees" => app.settings.folder.is_some(),
        "terminal.reading" if app.chat_shown() => has_pane,
        _ if id.starts_with("terminal.") => {
            matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Panel)
                && app.panes.get(app.focused).is_some()
                && (id != "terminal.reading" || app.panes[app.focused].kind.agent().is_some())
        }
        _ => true,
    }
}

fn debug_enabled(app: &App, id: &str) -> bool {
    let state = app
        .files
        .debug
        .session
        .as_ref()
        .map(|session| session.state);
    let paused = state == Some(SessionState::Paused);
    match id {
        "debug.continue" | "debug.step-over" | "debug.step-into" | "debug.step-out" => paused,
        "debug.pause" => state == Some(SessionState::Running),
        "debug.start" => !paused && app.files.folder.is_some(),
        "debug.breakpoint" => app.files.active_path().is_some(),
        _ => app.files.folder.is_some(),
    }
}

fn debug_messages(id: &str) -> Vec<Msg> {
    let control = |action| FilesMsg::DebugControl(action);
    let dialog = |message| {
        vec![
            Msg::Files(FilesMsg::SetMode(FilesMode::Debug)),
            Msg::Files(message),
        ]
    };
    let message = match id {
        "debug.run" => FilesMsg::DebugRun,
        "debug.start" => FilesMsg::DebugStart,
        "debug.hot" => FilesMsg::DebugHot,
        "debug.stop" => FilesMsg::DebugStop,
        "debug.restart" => FilesMsg::DebugRestart,
        "debug.add-config" => return dialog(FilesMsg::DebugAdd),
        "debug.edit-config" => return dialog(FilesMsg::DebugEdit),
        "debug.breakpoint" => FilesMsg::Breakpoint(BreakpointMsg::ToggleHere),
        "debug.continue" => control(DebugControl::Continue),
        "debug.pause" => control(DebugControl::Pause),
        "debug.step-over" => control(DebugControl::StepOver),
        "debug.step-into" => control(DebugControl::StepInto),
        "debug.step-out" => control(DebugControl::StepOut),
        _ => return Vec::new(),
    };
    vec![Msg::Files(message)]
}

fn terminal_open(app: &App) -> bool {
    matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Panel)
        && !app.show_settings
        && app.panes.get(app.focused).is_some()
}

fn search_sessions() -> Vec<Msg> {
    vec![Msg::Timeline(
        crate::app::session_timeline::TimelineMsg::Dialog(true),
    )]
}

fn tool(page: ToolPage) -> Vec<Msg> {
    vec![
        Msg::SetLayout(Layout::Tools),
        Msg::Tools(ToolsMsg::Select(page)),
    ]
}

/// Source control of the focused pane's folder, then `next`.
fn in_git(app: &App, next: FilesMsg) -> Vec<Msg> {
    vec![Msg::OpenPaneGit(app.focused), Msg::Files(next)]
}

fn folder_action(action: PaneFolder) -> Vec<Msg> {
    vec![Msg::StartUi(StartMsg::PaneFolder(action))]
}

fn pane_messages(app: &App, id: &str) -> Vec<Msg> {
    let on = |message: fn(u64) -> SidebarMsg| {
        session(app)
            .map(|s| vec![Msg::Sidebar(message(s))])
            .unwrap_or_default()
    };
    match id {
        // Over the terminal while one is shown, else over the chat.
        "terminal.reading" if app.chat_shown() => {
            vec![Msg::ChatView(ChatViewMsg::SummaryOpen)]
        }
        "terminal.reading" => vec![Msg::Term(TermMsg::ToggleSummary)],
        "terminal.reading-fold" => vec![Msg::Term(TermMsg::ToggleReading)],
        "terminal.outline" => vec![Msg::Term(TermMsg::ToggleOutline)],
        "terminal.previous-block" => vec![Msg::Term(TermMsg::JumpBlock(-1))],
        "terminal.next-block" => vec![Msg::Term(TermMsg::JumpBlock(1))],
        "terminal.previous-prompt" => vec![Msg::Term(TermMsg::JumpPrompt(-1))],
        "terminal.next-prompt" => vec![Msg::Term(TermMsg::JumpPrompt(1))],
        "terminal.copy-reply" => vec![Msg::Term(TermMsg::CopyReply)],
        "terminal.copy-prompt" => vec![Msg::Term(TermMsg::CopyPrompt)],
        "pane.maximize" if app.layout == Layout::Focus => {
            vec![Msg::Sidebar(SidebarMsg::Restore)]
        }
        "pane.maximize" => on(SidebarMsg::Maximize),
        "pane.next" => vec![Msg::Cycle(true)],
        "pane.previous" => vec![Msg::Cycle(false)],
        "pane.next-attention" => next_attention(app)
            .map(|s| vec![Msg::Sidebar(SidebarMsg::Open(s))])
            .unwrap_or_default(),
        "pane.find" if app.layout == Layout::Files => {
            vec![Msg::Files(FilesMsg::SetMode(FilesMode::Search))]
        }
        "pane.find" if terminal_open(app) => vec![Msg::Term(TermMsg::Find(FindMsg::Open))],
        "pane.find" => search_sessions(),
        "pane.diff" | "pane.changes" => vec![Msg::OpenPaneGit(app.focused)],
        "git.switch" => in_git(app, FilesMsg::ScmBranches),
        "git.stash" => in_git(app, FilesMsg::ScmQuick(ScmQuickAction::Stash)),
        "git.stash-pop" => in_git(app, FilesMsg::ScmQuick(ScmQuickAction::StashPop)),
        "git.fetch" => in_git(app, FilesMsg::ScmQuick(ScmQuickAction::Fetch)),
        "git.pull" => in_git(app, FilesMsg::ScmAction(ScmAction::Pull)),
        "pane.vscode" => folder_action(PaneFolder::VsCode),
        "pane.explorer" => folder_action(PaneFolder::Explorer),
        "pane.terminal" => folder_action(PaneFolder::Terminal),
        "pane.inventory" => on(SidebarMsg::PaneInventory),
        "pane.close" => match app.panes.get(app.focused) {
            Some(pane) => vec![Msg::Tabs(TabsMsg::AskClosePane(pane.snapshot.session.0))],
            None => Vec::new(),
        },
        "pane.move-left" => vec![Msg::Tabs(TabsMsg::Move(Place::Back))],
        "pane.move-right" => vec![Msg::Tabs(TabsMsg::Move(Place::Forward))],
        "pane.move-first" => vec![Msg::Tabs(TabsMsg::Move(Place::First))],
        "pane.move-last" => vec![Msg::Tabs(TabsMsg::Move(Place::Last))],
        _ => pane_number(id)
            .and_then(|at| crate::app::tabs::fronts(app).get(at).copied())
            .map(|index| vec![Msg::Focus(index)])
            .unwrap_or_default(),
    }
}

fn files_messages(id: &str) -> Vec<Msg> {
    let message = match id {
        "files.definition" => FilesMsg::NavigationGo(NavQuery::Definition),
        "files.implementation" => FilesMsg::NavigationGo(NavQuery::Implementation),
        "files.references" => FilesMsg::NavigationGo(NavQuery::References),
        "files.back" => FilesMsg::NavigationBack,
        "files.forward" => FilesMsg::NavigationForward,
        "files.rename" => FilesMsg::NavigationRenameStart,
        "files.calls" => FilesMsg::NavigationCalls(CallDirection::Incoming),
        "files.stale" => FilesMsg::StaleCallersRun,
        "files.copyDiagram" => FilesMsg::Preview(PreviewMsg::CopyDiagram),
        "files.saveDiagram" => FilesMsg::Preview(PreviewMsg::SaveDiagram),
        _ => return Vec::new(),
    };
    vec![Msg::Files(message)]
}

fn view_messages(app: &App, id: &str) -> Vec<Msg> {
    let layout = |layout| vec![Msg::SetLayout(layout)];
    let settings = || (!app.show_settings).then_some(Msg::ToggleSettings);
    match id {
        "view.sidebar" => vec![Msg::Sidebar(SidebarMsg::Collapse)],
        "sidebar.filter" => vec![Msg::Sidebar(SidebarMsg::Find)],
        "view.files" => layout(Layout::Files),
        "view.agents" => settings()
            .into_iter()
            .chain([Msg::SettingsSectionChanged(SettingsSection::Agents)])
            .collect(),
        "view.missions" => layout(Layout::Missions),
        "view.work" => layout(Layout::Delivery),
        "view.home" => layout(Layout::Home),
        "view.grid-layout" => layout(Layout::Grid),
        "view.board" => layout(Layout::Board),
        "view.panel" => layout(Layout::Panel),
        "view.toggleDim" => vec![Msg::Sessions(SessionsMsg::Dim)],
        "view.gridFocus" => vec![Msg::Sessions(SessionsMsg::Style(GridStyle::Focus))],
        "view.gridTiles" => vec![Msg::Sessions(SessionsMsg::Style(GridStyle::Tiles))],
        "view.grid" if super::is_sessions(app.layout) => layout(app.layout),
        "view.grid" => vec![Msg::Sessions(SessionsMsg::Open)],
        "view.mcp" => layout(Layout::Mcp),
        "view.workshop" => layout(Layout::Workshop),
        "view.orchestrator" => layout(Layout::Orchestrator),
        "view.skills" => layout(Layout::Skills),
        "view.usage" => layout(Layout::Usage),
        "view.projects" => layout(Layout::Projects),
        "view.inbox" if app.layout == Layout::Inbox => layout(Layout::Grid),
        "view.inbox" => layout(Layout::Inbox),
        "view.session-panel" if app.side_tab_on_screen().is_some() => vec![Msg::TogglePanel],
        "view.session-panel" => vec![Msg::Sessions(SessionsMsg::Tab(app.side_tab()))],
        "view.settings" => settings().into_iter().collect(),
        "app.theme" => settings()
            .into_iter()
            .chain([Msg::SettingsScroll(0.0)])
            .collect(),
        "view.mini" => vec![Msg::ToggleMini],
        _ => Vec::new(),
    }
}

/// The messages that run the command, in order.
pub(super) fn messages(app: &App, id: &str) -> Vec<Msg> {
    match id {
        "relay.open" => vec![Msg::StartUi(StartMsg::Chat(ChatMsg::Open))],
        "timeline.search-all" => vec![
            Msg::Timeline(crate::app::session_timeline::TimelineMsg::Open),
            Msg::Timeline(crate::app::session_timeline::TimelineMsg::Scope(true)),
        ],
        "view.toggleTagColors" => vec![Msg::SettingsScreen(SettingsMsg::TagColours(
            !app.settings.color_sessions_by_tag,
        ))],
        "view.brief" => vec![Msg::SetLayout(Layout::TeamBoard)],
        "app.whats-new" => vec![Msg::WhatsNew(Some(false))],
        "day.play" => vec![Msg::Day(DayMsg::Open)],
        "session.broadcast" => vec![Msg::Sidebar(SidebarMsg::Broadcast(
            crate::app::broadcast::BroadcastMsg::Open(None),
        ))],
        "session.timeline" => vec![Msg::Timeline(
            crate::app::session_timeline::TimelineMsg::Open,
        )],
        "session.new" if app.start.new.is_none() => {
            vec![Msg::StartUi(StartMsg::New(NewMsg::Open))]
        }
        "session.new-other" => (!app.show_new)
            .then_some(Msg::ToggleNew)
            .into_iter()
            .chain([Msg::NewOther])
            .collect(),
        "view.sessionSearch" => search_sessions(),
        "view.quickopen" => vec![Msg::Files(FilesMsg::FocusFileFilter)],
        "session.when-done" => session(app)
            .map(|id| vec![Msg::WhenDone(RuleMsg::Open(SessionId(id)))])
            .unwrap_or_default(),
        "session.resume" if !app.show_resume => vec![Msg::ToggleResume],
        "database.beside" => vec![Msg::Databases(crate::app::DbMsg::Beside(
            crate::app::BesideMsg::Open,
        ))],
        "layout.restore-earlier" => vec![Msg::Layouts(LayoutMsg::RestoreEarlier)],
        "layout.save" => vec![Msg::Layouts(LayoutMsg::Save)],
        "layout.manage" if !app.sessions.layouts_open => vec![Msg::Sessions(SessionsMsg::Layouts)],
        "compare.open" => vec![Msg::Compare(crate::app::compare::CompareMsg::Open)],
        "files.branch" => vec![
            Msg::Files(FilesMsg::SetMode(FilesMode::SourceControl)),
            Msg::Files(FilesMsg::ScmBranches),
        ],
        "tools.jwt" => tool(ToolPage::Jwt),
        "tools.json" => tool(ToolPage::Json),
        "tools.encrypt" => tool(ToolPage::Encrypt),
        "tools.regex" => tool(ToolPage::Regex),
        "tools.diff" => tool(ToolPage::Diff),
        "tools.converter" => tool(ToolPage::Converter),
        "http.open" => vec![Msg::SetLayout(Layout::Http)],
        "http.paste" => vec![Msg::Http(crate::app::http::HttpMsg::Tree(
            crate::app::http::tree_ops::TreeMsg::PasteCurl,
        ))],
        "http.new" => vec![
            Msg::SetLayout(Layout::Http),
            Msg::Http(crate::app::http::HttpMsg::AddRequest),
        ],
        "app.shortcuts" => vec![Msg::Commands(crate::app::palette::CommandMsg::OpenSheet)],
        "app.updates" => vec![Msg::CheckUpdates],
        "app.setup" => vec![Msg::SettingsScreen(SettingsMsg::More(MoreMsg::Guide(
            Some(None),
        )))],
        "replay.open" => vec![Msg::Commands(
            crate::app::palette::CommandMsg::OpenRecordings,
        )],
        "agents.pause-all" => vec![Msg::Sidebar(SidebarMsg::Project(ProjectMsg::AskPauseAll))],
        "project.cleanup-worktrees" => vec![
            Msg::SetLayout(Layout::Delivery),
            Msg::Delivery(DeliveryMsg::OpenCleanup),
        ],
        "notifications.open" if !app.notes.open => vec![Msg::Notes(NotesMsg::Toggle)],
        "clipboard.open" if !app.clips.open => vec![Msg::Clips(ClipsMsg::Toggle)],
        "settings.export" => vec![Msg::ExportSettings],
        "settings.import" => vec![Msg::ImportSettings],
        "tab.next" => vec![Msg::Tabs(TabsMsg::Cycle(true))],
        "tab.previous" => vec![Msg::Tabs(TabsMsg::Cycle(false))],
        _ if ["pane.", "git.", "terminal."]
            .iter()
            .any(|group| id.starts_with(group)) =>
        {
            pane_messages(app, id)
        }
        "files.replace" => vec![Msg::Files(FilesMsg::Shell(ShellMsg::ReplaceFocus))],
        _ if id.starts_with("files.") => {
            shell_messages(app, id).unwrap_or_else(|| files_messages(id))
        }
        _ if id.starts_with("debug.") => debug_messages(id),
        _ => view_messages(app, id),
    }
}

/// The finder, the side editor and the panels of the Files screen.
fn shell_messages(app: &App, id: &str) -> Option<Vec<Msg>> {
    let finder = |mode, tab, query: &str| {
        FilesMsg::Shell(ShellMsg::FinderOpen(mode, tab, query.to_string()))
    };
    let goto = |query| finder(FinderMode::Goto, FinderTab::All, query);
    let path = app.files.active_path().map(str::to_string);
    let message = match id {
        "files.goto" => goto(""),
        "files.gotoFiles" => goto("/"),
        "files.gotoSymbols" => goto("#"),
        "files.symbol" => finder(FinderMode::FileSymbols, FinderTab::Symbols, ""),
        "files.line" => goto(":"),
        "files.toSide" => FilesMsg::Shell(ShellMsg::OpenSide(path?)),
        "files.closeTab" => FilesMsg::Shell(ShellMsg::TabClose(path?)),
        "files.explorer" => FilesMsg::Shell(ShellMsg::ExplorerToggle),
        "files.inspector" => FilesMsg::InspectorToggle,
        "files.worktrees" => FilesMsg::Shell(ShellMsg::Worktrees),
        "files.follow" => FilesMsg::Shell(ShellMsg::FollowToggle),
        "files.ask" => FilesMsg::AskAgent,
        "files.nextProblem" => FilesMsg::Editor(EditorMsg::NextProblem(true)),
        "files.previousProblem" => FilesMsg::Editor(EditorMsg::NextProblem(false)),
        "files.nextChange" => FilesMsg::Editor(EditorMsg::NextChange(true)),
        "files.previousChange" => FilesMsg::Editor(EditorMsg::NextChange(false)),
        _ => return None,
    };
    Some(vec![Msg::Files(message)])
}
