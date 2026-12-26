//! The right side panel: whether it is open, which tab shows, and what each tab has loaded. The window's messages that
//! change it are handled in `app::panel`; the drawing is in `view::panel`.

use crate::accounts_view::AccountsView;
use crate::mcp_form::McpForm;
use crate::mcp_service::McpSnapshot;
use crate::services::AccountOp;
use crate::skills_view::{SkillFilter, SkillKind};
use crate::usage_view::UsageView;
use dawsha_agents::inventory::ChatInventory;
use dawsha_agents::worker_logs::WorkerRow;
use dawsha_core::ids::SessionId;
use dawsha_core::recording::RecordingEntry;
use dawsha_mcp::McpStatusReport;
use dawsha_skills::{SkillEntry, SkillStatus};
use std::time::{Duration, Instant};

/// How long the panel waits before it reads the session log again while it is shown.
pub const SESSION_REFRESH: Duration = Duration::from_secs(3);
/// How often the In this chat tab refreshes cross-agent workers (Dawsha 1 scans every 10 seconds).
pub const WORKERS_REFRESH: Duration = Duration::from_secs(10);
/// How long Settings > Accounts waits before it asks for the limits again while it is open (Dawsha 1's limits tick is a minute).
pub const LIMITS_REFRESH: Duration = Duration::from_secs(60);

/// What the panel holds, and the places its older tabs lead to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanelTab {
    /// The saved Claude accounts.
    Accounts,
    /// Today's and this week's usage.
    Usage,
    /// The installed skills and agents, and the Dawsha skill.
    Skills,
    /// The session panel beside the sessions.
    #[default]
    Session,
    /// The focused session's live chat inventory.
    InChat,
    /// The sessions the supervisor has recorded.
    Recordings,
    /// What the focused session did.
    Timeline,
}

impl PanelTab {
    /// The tab with this lower-case name (`accounts`, `usage`, `skills`, `session`).
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "accounts" => Some(Self::Accounts),
            "usage" => Some(Self::Usage),
            "skills" => Some(Self::Skills),
            "session" => Some(Self::Session),
            "in this chat" | "in_chat" => Some(Self::InChat),
            "recordings" => Some(Self::Recordings),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
/// Everything the side panel remembers.
pub struct Panel {
    /// Whether the panel is shown.
    pub open: bool,
    /// The tab that is shown.
    pub tab: PanelTab,
    /// Whether the Side panel layout shows In this chat.
    pub side_chat: bool,
    /// Whether the Side panel shows the Plan tab.
    pub side_plan: bool,
    /// The Usage tab's data.
    pub usage: UsageState,
    /// The Accounts tab's data.
    pub accounts: AccountsState,
    /// The Skills tab's data.
    pub skills: SkillsState,
    /// The MCP servers section of Settings' data.
    pub mcp: McpState,
    /// What the session panel reads about the focused pane.
    pub session: SessionState,
    /// The Recordings tab's data.
    pub recordings: RecordingsState,
    /// The Timeline tab's data.
    pub timeline: crate::app::session_timeline::Timeline,
}

/// What the Usage tab has loaded.
#[derive(Debug)]
pub struct UsageState {
    /// The last usage that loaded.
    pub view: Option<UsageView>,
    /// Why the last read failed, when it did.
    pub error: Option<String>,
    /// True while a read is running.
    pub loading: bool,
    /// When the last read finished.
    pub loaded_at: Option<Instant>,
    /// Selected CSV export range.
    pub export_range: dawsha_usage::csv::ExportRange,
    /// Selected CSV row grouping.
    pub export_grouping: dawsha_usage::csv::ExportGrouping,
    /// Last CSV file written by this window.
    pub export_file: Option<std::path::PathBuf>,
    /// CSV export is running.
    pub exporting: bool,
    /// The folder and file name an export waits to replace.
    pub replace: Option<(std::path::PathBuf, String)>,
}

impl Default for UsageState {
    fn default() -> Self {
        Self {
            view: None,
            error: None,
            loading: false,
            loaded_at: None,
            export_range: dawsha_usage::csv::ExportRange::Month,
            export_grouping: dawsha_usage::csv::ExportGrouping::DayProjectAgent,
            export_file: None,
            exporting: false,
            replace: None,
        }
    }
}

/// What the Accounts tab has loaded.
#[derive(Debug, Default)]
pub struct AccountsState {
    /// The accounts as they were last read.
    pub view: Option<AccountsView>,
    /// Why the last action or read failed, when it did.
    pub error: Option<String>,
    /// A sentence about the last action, such as what it switched to.
    pub message: Option<String>,
    /// True while an action or a read is running.
    pub busy: bool,
    /// The change waiting for the user's confirmation.
    pub confirm: Option<Confirm>,
    /// When the accounts were last asked for, with the limits that are due fetched.
    pub refreshed_at: Option<Instant>,
    /// True while the person confirms opening Claude to add an account.
    pub confirm_add: bool,
    /// The saved account being renewed, when this is a login update.
    pub add_replace_id: Option<String>,
    /// True when a successful Begin Add reply should open a new Claude session.
    pub open_login_after_add: Option<u64>,
    /// The id of the account whose display name is being edited.
    pub editing_id: Option<String>,
    /// The in-progress display name, kept separate until Save is pressed.
    pub editing_label: String,
    /// Account whose rare actions menu is open.
    pub account_menu: Option<String>,
    /// Account being dragged to another position.
    pub drag_source: Option<String>,
    /// Account currently under the dragged account.
    pub drag_target: Option<String>,
    /// Matched Claude conversations waiting for the Ask choice in an account switch.
    pub tabs_choice: Option<Vec<ClaudeResumeTab>>,
    /// Claude conversations to resume after one successful account switch request.
    pub restart_after_switch: Option<(u64, Vec<ClaudeResumeTab>)>,
    /// When the near-limit check last asked for the accounts.
    pub watched_at: Option<Instant>,
    /// The near-limit check's read that is still out.
    pub watch_id: Option<u64>,
    /// Why the last near-limit read failed, until one works.
    pub watch_error: Option<String>,
    /// The switch that is waiting for its answer.
    pub switching: Option<PendingSwitch>,
    /// The sentence about the last switch, with its Undo.
    pub notice: Option<AccountNotice>,
    /// Restarted Claude tabs whose new session has not shown up yet.
    pub resuming: Vec<PendingResume>,
    /// Restarted Claude tabs that did not start, kept so they can be tried again.
    pub resume_failed: Vec<FailedResume>,
    /// Who opened a restarted pane, kept until its start time is known.
    pub openers: Vec<(SessionId, crate::settings::AgentOpened)>,
}

/// What to say when a switch answers.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingSwitch {
    /// The accounts job that switches.
    pub request_id: u64,
    /// The id of the account in use before, when it is a saved one.
    pub from: Option<String>,
    /// The name of the account switched to.
    pub name: String,
    /// Whether open Claude tabs restart.
    pub restart: bool,
    /// How many tabs restart.
    pub tabs: usize,
    /// The near-limit decision, when Dawsha switched by itself.
    pub auto: Option<dawsha_accounts::RotationDecision>,
}

/// A sentence shown after a switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountNotice {
    /// The sentence.
    pub text: String,
    /// The account to go back to, and whether the tabs restart again.
    pub undo: Option<(String, bool)>,
}

/// A restarted Claude tab waiting for its new session, which takes the old pane's place.
#[derive(Debug, Clone)]
pub struct PendingResume {
    /// The pane being replaced.
    pub old: SessionId,
    /// The folder the new session starts in.
    pub cwd: String,
    /// The conversation it continues by id.
    pub conversation: Option<String>,
    /// The arguments after the program.
    pub args: Vec<String>,
    /// The command line the supervisor will report for the new session.
    pub command: String,
    /// When it was asked for.
    pub since: Instant,
}

/// A restarted Claude tab that did not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedResume {
    /// The pane it was to replace.
    pub old: SessionId,
    /// The folder it was to start in.
    pub cwd: String,
    /// The conversation it was to continue.
    pub conversation: Option<String>,
    /// The arguments to try again with.
    pub args: Vec<String>,
    /// What went wrong.
    pub reason: String,
}

/// A running Claude pane and the information needed to resume it after an account switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeResumeTab {
    /// The current native terminal session.
    pub session: SessionId,
    /// Claude's conversation id matched to the terminal.
    pub conversation: Option<String>,
    /// The folder in which the terminal was started.
    pub cwd: String,
}

/// A switch or removal waiting for the user to confirm it, with the account's name for the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    /// The change to make on confirm.
    pub op: AccountOp,
    /// The account's name, shown in the dialog's message and on its button.
    pub label: String,
}

/// What the Skills tab has loaded and what the user has picked in it.
#[derive(Debug, Default)]
pub struct SkillsState {
    /// Every installed skill and agent, as last scanned; None until the first scan finishes.
    pub entries: Option<Vec<SkillEntry>>,
    /// The Dawsha skill's state for Claude and Codex, as last read.
    pub status: Option<SkillStatus>,
    /// Whether the list shows skills or agents.
    pub kind: SkillKind,
    /// Which provider's items the list shows.
    pub filter: SkillFilter,
    /// The search text, matched against names, paths and projects.
    pub search: String,
    /// Why the last scan or change failed, when it did.
    pub error: Option<String>,
    /// A sentence about the last change or export, such as what was exported.
    pub message: Option<String>,
    /// True while a scan, change or export is running.
    pub busy: bool,
    /// True while the Remove question for the Dawsha skill is open.
    pub confirm_remove: bool,
    /// The files the Replace question is about; empty while it is closed.
    pub replace: Vec<std::path::PathBuf>,
}

/// What the MCP section of Settings has loaded, the form while it is open, and the Remove question waiting for confirmation.
#[derive(Debug, Default)]
pub struct McpState {
    /// The servers as last read; None until the first read finishes.
    pub snapshot: Option<McpSnapshot>,
    /// Claude Code's live status for the servers, as last checked.
    pub status: Option<McpStatusReport>,
    /// True while the status check runs.
    pub status_loading: bool,
    /// Why the last read or change failed, when it did.
    pub error: Option<String>,
    /// True while a read or a change runs.
    pub busy: bool,
    /// The search text, matched against names and scopes.
    pub query: String,
    /// The Add or Edit form, while it is open.
    pub form: Option<McpForm>,
    /// The server the user asked to remove, until they confirm or cancel.
    pub confirm_remove: Option<McpRemove>,
    /// The open rows and the value on screen.
    pub details: crate::mcp_details::McpDetailsState,
}

/// A server waiting to be removed, with the name for the dialog's message and button and where it is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpRemove {
    /// The listed server's id.
    pub id: String,
    /// The server's name, shown in the dialog.
    pub name: String,
    /// The agent, scope and file the server is saved in, shown in the dialog.
    pub place: String,
}

/// The cards of the In this chat tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChatCard {
    /// The plan's steps.
    Todo,
    /// Connector servers and their calls.
    Connectors,
    /// Files read and changed.
    Files,
    /// Skills used.
    Skills,
    /// Published pages.
    Artifacts,
    /// Pull requests.
    Pulls,
    /// Sub-agents and workers.
    Helpers,
    /// Shell commands run.
    Commands,
    /// Dev servers the session holds.
    Ports,
}

impl ChatCard {
    /// Every card, in the order they stand until the person drags one.
    pub const ALL: [Self; 9] = [
        Self::Todo,
        Self::Files,
        Self::Helpers,
        Self::Commands,
        Self::Connectors,
        Self::Pulls,
        Self::Skills,
        Self::Artifacts,
        Self::Ports,
    ];

    /// The order before 2.0.4. It was saved for everyone, dragged or not.
    pub const BEFORE: [Self; 9] = [
        Self::Todo,
        Self::Connectors,
        Self::Files,
        Self::Commands,
        Self::Skills,
        Self::Artifacts,
        Self::Pulls,
        Self::Helpers,
        Self::Ports,
    ];

    /// The saved word.
    pub fn id(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Connectors => "connectors",
            Self::Files => "files",
            Self::Commands => "commands",
            Self::Skills => "skills",
            Self::Artifacts => "artifacts",
            Self::Pulls => "pulls",
            Self::Helpers => "helpers",
            Self::Ports => "ports",
        }
    }
}

/// What a row's menu does.
#[derive(Debug, Clone)]
pub enum RowAction {
    Copy(String),
    Browser(String),
    /// Types `@path` into the session, unsent.
    AddToPrompt(String),
    /// Opens a file: the project folder and the path inside it.
    OpenInFiles(String, String),
    Move(ChatCard, isize),
    ResetOrder,
    /// Short rows on or off.
    Density(bool),
    /// An entry shown greyed out.
    Nothing,
    Separator,
    /// Shows what changed in a file: the project folder and the path inside it.
    ShowChanges(String, String),
    /// Opens an address in Dawsha's own browser.
    InDawsha(String),
    /// Asks before stopping the process on this port: its pid and port.
    StopPort(u32, u16),
    /// Types `/mcp` in the focused session.
    Reconnect,
    Settings(crate::app::SettingsSection),
}

/// Which files the Files card lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FileFilter {
    /// Every file.
    #[default]
    All,
    /// Edited or created files.
    Changed,
    /// Files only read.
    Read,
}

/// What the user opened and folded in the In this chat tab.
#[derive(Debug, Default)]
pub struct InChatUi {
    /// The plan from outside the project that is being shown.
    pub plan: Option<PlanView>,
    /// Cards folded to their title.
    pub folded: std::collections::BTreeSet<ChatCard>,
    /// The connector whose calls are listed.
    pub open_connector: Option<String>,
    /// Folders closed in the file tree.
    pub closed_folders: std::collections::BTreeSet<String>,
    /// Which files are listed.
    pub filter: FileFilter,
    /// Whether the pull requests that are not open are listed.
    pub earlier_open: bool,
    /// Whether every kept command is listed.
    pub all_commands: bool,
    /// How many more pages of file rows "Show more" has asked for.
    pub more_files: usize,
    /// Whether a long to-do list shows its finished steps.
    pub done_steps: bool,
    /// The open row or card menu and where it was pressed.
    pub menu: Option<(Vec<(String, RowAction)>, iced::Point)>,
    /// The "Continue in a new session" dialog.
    pub next: Option<crate::app::in_chat::Continue>,
    /// The card being dragged by its grip, and the card the pointer is over.
    pub drag: Option<(ChatCard, ChatCard)>,
    /// The port waiting for "Stop" to be confirmed.
    pub stop: Option<crate::services_ui::Ask>,
    /// When `/mcp` was last typed for a reconnect.
    pub mcp_sent: Option<Instant>,
    /// Whether the side panel's More list of tabs is open.
    pub tabs_more: bool,
    /// The empty kind whose sentence shows under the "Nothing yet" line.
    pub open_empty: Option<ChatCard>,
    /// The section folded or unfolded last, and when, which eases its height.
    pub turned: Option<(ChatCard, Instant)>,
    /// Short rows, from Settings.
    pub compact: bool,
    /// Whether what the agent just touched is marked, from Settings.
    pub live: bool,
    /// What each row said at the last read, to tell what moved.
    seen: Option<std::collections::HashMap<String, String>>,
    /// The rows that moved, and when.
    fresh: std::collections::HashMap<String, (std::time::Instant, bool)>,
}

/// How long a row that moved stays marked.
const LIVE: std::time::Duration = std::time::Duration::from_secs(6);

impl InChatUi {
    /// What each row of a read says, which [`Self::observe`] compares with the read before. It
    /// grows with the session, so it is made off the window's thread.
    pub fn marks(
        inventory: &dawsha_agents::inventory::ChatInventory,
    ) -> std::collections::HashMap<String, String> {
        let connectors = inventory
            .connectors
            .iter()
            .map(|c| (format!("connector:{}", c.name), c.calls.to_string()));
        let files = inventory.files.iter().map(|f| {
            (
                format!("file:{}", f.path),
                format!("{}/{}", f.reads, f.edits),
            )
        });
        let artifacts = inventory
            .artifacts
            .iter()
            .map(|a| (format!("artifact:{}", a.key), a.publishes.to_string()));
        let pulls = inventory
            .pulls
            .iter()
            .map(|p| (format!("pull:{}", p.url), p.state.clone()));
        let commands = inventory
            .commands
            .recent
            .iter()
            .map(|c| (format!("command:{}", c.id), c.failed.to_string()));
        let skills = inventory
            .skills
            .iter()
            .map(|s| (format!("skill:{}", s.name), s.uses.to_string()));
        let steps = inventory
            .plan
            .iter()
            .map(|s| (format!("todo:{}", s.label), s.status.clone()));
        connectors
            .chain(files)
            .chain(artifacts)
            .chain(pulls)
            .chain(commands)
            .chain(skills)
            .chain(steps)
            .collect()
    }

    /// Compares a read's [`Self::marks`] with those before, which it hands back so that they are
    /// let go off the window's thread. The first read only learns what is there.
    pub fn observe(
        &mut self,
        next: std::collections::HashMap<String, String>,
    ) -> std::collections::HashMap<String, String> {
        let now = std::time::Instant::now();
        self.fresh
            .retain(|_, (at, _)| now.duration_since(*at) < LIVE);
        if let Some(seen) = &self.seen {
            for (key, value) in &next {
                let was = seen.get(key);
                if was != Some(value) {
                    self.fresh.insert(key.clone(), (now, was.is_none()));
                }
            }
        }
        self.seen.replace(next).unwrap_or_default()
    }

    /// Forgets what was read, for another session.
    pub fn forget(&mut self) {
        self.seen = None;
        self.fresh.clear();
    }

    /// When the row moved and whether it is new, while it stays marked. Never with the setting
    /// off or with reduced motion.
    pub fn moved(&self, key: &str) -> Option<(std::time::Instant, bool)> {
        self.fresh
            .get(key)
            .copied()
            .filter(|(at, _)| self.moving() && at.elapsed() < LIVE)
    }

    /// Whether a folded section is still closing, so its rows are still wanted.
    pub fn closing(&self, card: ChatCard) -> bool {
        self.turned.is_some_and(|(of, at)| {
            of == card && crate::ui::motion::moving(at, crate::ui::motion::FOLD)
        })
    }

    /// Whether the tab may animate what changed.
    pub fn moving(&self) -> bool {
        self.live && !crate::ui::motion::reduced()
    }
}

/// The kinds with nothing to list, in the person's order: they share one line at the end. `has_todo` is the list
/// the agent's own file gives, `helpers` and `ports` how many there are.
pub fn nothing_yet(
    order: &[ChatCard],
    inventory: &ChatInventory,
    has_todo: bool,
    helpers: usize,
    ports: usize,
) -> Vec<ChatCard> {
    order
        .iter()
        .copied()
        .filter(|card| match card {
            ChatCard::Todo => inventory.plan.is_empty() && !has_todo,
            ChatCard::Connectors => {
                inventory.connectors.is_empty() && inventory.failed_servers.is_empty()
            }
            ChatCard::Files => inventory.files.is_empty(),
            ChatCard::Commands => inventory.commands.count == 0,
            ChatCard::Skills => inventory.skills.is_empty(),
            ChatCard::Artifacts => inventory.artifacts.is_empty(),
            ChatCard::Pulls => inventory.pulls.is_empty(),
            ChatCard::Helpers => helpers == 0,
            ChatCard::Ports => ports == 0,
        })
        .collect()
}

/// A to-do list longer than this folds its finished steps, so what is left stays in sight.
const STEPS_SHOWN: usize = 8;

/// How many finished steps a list of these statuses folds away.
pub fn folded_steps<'a>(statuses: impl Iterator<Item = &'a str>) -> usize {
    let (mut all, mut done) = (0, 0);
    for status in statuses {
        all += 1;
        done += usize::from(status == "completed");
    }
    if all > STEPS_SHOWN {
        done
    } else {
        0
    }
}

/// A plan shown read-only over the window.
#[derive(Debug, Clone)]
pub struct PlanView {
    pub path: String,
    pub title: String,
    pub blocks: std::sync::Arc<Vec<dawsha_chat::markdown::Block>>,
}

/// A press in the In this chat tab.
#[derive(Debug, Clone)]
pub enum InChatMsg {
    /// Folds or unfolds a card.
    Fold(ChatCard),
    /// Opens or closes the list of the tabs that do not fit.
    TabsMore,
    /// Shows or hides the sentence of a kind with nothing to list.
    Empty(ChatCard),
    /// Opens or closes a connector's calls.
    Connector(String),
    /// Opens or closes a folder of the file tree.
    Folder(String),
    /// Picks which files are listed.
    Filter(FileFilter),
    /// Shows or hides the earlier pull requests.
    Earlier,
    /// Lists every kept command.
    AllCommands,
    /// Shows or folds the finished steps of a long to-do list.
    DoneSteps,
    /// Lists another page of files.
    MoreFiles,
    /// Opens a menu at the pointer.
    Menu(Vec<(String, RowAction)>),
    CloseMenu,
    Do(RowAction),
    /// Opens the session's written plan.
    OpenPlan,
    /// The plan was read, or why it could not be.
    PlanRead(Result<PlanView, String>),
    ClosePlan,
    /// Opens a card's own menu.
    CardMenu(ChatCard),
    /// Unfolds a card and scrolls to it.
    GoTo(ChatCard),
    StopYes,
    StopNo,
    Stopped(Result<String, String>),
    /// Moves a card this many places.
    Move(ChatCard, isize),
    ResetOrder,
    /// A card's grip is pressed.
    DragStart(ChatCard),
    /// The dragged card is over this one.
    DragOver(ChatCard),
    /// The pointer is let go, which moves the dragged card there.
    Drop,
    DragCancel,
    Continue,
    ContinueEdit(iced::widget::text_editor::Action),
    ContinueStart,
    ContinueCancel,
    CopySaved,
    RevealSaved,
}

impl InChatUi {
    /// Applies one press.
    pub fn update(&mut self, message: InChatMsg) {
        match message {
            InChatMsg::Fold(card) => {
                if !self.folded.remove(&card) {
                    self.folded.insert(card);
                }
                self.turned = Some((card, Instant::now()));
            }
            InChatMsg::TabsMore => self.tabs_more = !self.tabs_more,
            InChatMsg::Empty(card) => {
                self.open_empty = (self.open_empty != Some(card)).then_some(card);
            }
            InChatMsg::Connector(name) => {
                let open = self.open_connector.as_ref() == Some(&name);
                self.open_connector = (!open).then_some(name);
            }
            InChatMsg::Folder(path) => {
                if !self.closed_folders.remove(&path) {
                    self.closed_folders.insert(path);
                }
            }
            InChatMsg::Filter(filter) => {
                self.filter = filter;
                self.more_files = 0;
            }
            InChatMsg::MoreFiles => self.more_files = self.more_files.saturating_add(1),
            InChatMsg::Earlier => self.earlier_open = !self.earlier_open,
            InChatMsg::AllCommands => self.all_commands = true,
            InChatMsg::DoneSteps => self.done_steps = !self.done_steps,
            _ => {}
        }
    }

    /// Forgets what belonged to one session; folded cards stay folded.
    pub fn leave_session(&mut self) {
        self.open_connector = None;
        self.open_empty = None;
        self.turned = None;
        self.tabs_more = false;
        self.closed_folders.clear();
        self.filter = FileFilter::default();
        self.earlier_open = false;
        self.all_commands = false;
        self.done_steps = false;
        self.more_files = 0;
        self.menu = None;
        self.next = None;
        self.stop = None;
        self.plan = None;
        self.mcp_sent = None;
    }
}

/// The pane a panel tells about, with the agent session it runs.
pub type PanelOf = (dawsha_core::ids::SessionId, Option<String>);

/// What the session panel has loaded for the focused pane.
#[derive(Debug, Default)]
pub struct SessionState {
    /// Whose log everything below came from.
    pub of: Option<PanelOf>,
    /// Cross-agent workers linked to the focused session.
    pub workers: Vec<WorkerRow>,
    /// What is opened and folded in the In this chat tab.
    pub ui: InChatUi,
    /// What the reads remember between refreshes.
    pub(crate) reader: std::sync::Arc<std::sync::Mutex<crate::app::chat_reader::ChatReader>>,
    /// True while a process and worker-log scan is running.
    pub workers_loading: bool,
    /// When the worker list was last refreshed.
    pub workers_loaded_at: Option<Instant>,
    /// Worker request generation used to discard late answers.
    pub workers_generation: u64,
    /// The worker whose detail row is open.
    pub open_worker: Option<String>,
    /// Why the worker scan failed.
    pub workers_error: Option<String>,
    /// Parsed to-dos, transcript helpers, connectors, skills and pull requests.
    pub inventory: ChatInventory,
    /// The written plan among the session's files.
    pub plan_file: Option<crate::plan_file::PlanDoc>,
    /// The Files card's tree of `inventory.files`, made with the read.
    pub file_tree: crate::chat_files::FileTree,
    /// The read before this one, kept until the next read lets it go off the window's thread.
    pub(crate) spent: Option<Box<crate::chat_files::InventoryRead>>,
    /// True while the focused transcript inventory is being refreshed.
    pub inventory_loading: bool,
    /// When the focused transcript inventory was last refreshed.
    pub inventory_loaded_at: Option<Instant>,
    /// Generation used to discard stale focused-session inventory replies.
    pub inventory_generation: u64,
    /// Why the focused transcript inventory could not be read.
    pub inventory_error: Option<String>,
}

/// What the Recordings tab has loaded and the delete waiting for confirmation.
#[derive(Debug, Default)]
pub struct RecordingsState {
    /// The recordings the supervisor listed, newest first; None until the first list arrives.
    pub entries: Option<Vec<RecordingEntry>>,
    /// Search text for the recording picker list.
    pub query: String,
    /// Rows matching the search text, prepared when input or the recording list changes.
    pub filtered_entries: Vec<RecordingEntry>,
    /// The recording the user asked to delete, until they confirm or cancel.
    pub confirm: Option<RecordingDelete>,
    /// Count and size loaded from the recordings folder.
    pub stats: Option<dawsha_recordings::Stats>,
    /// True while the statistics read runs.
    pub stats_loading: bool,
    /// How many stopped recordings the user asked to delete, until confirmation or cancellation.
    pub confirm_all_count: Option<usize>,
    /// True while a confirmed bulk delete is awaiting the supervisor reply.
    pub delete_all_pending: bool,
    /// The number named in the active bulk-delete confirmation.
    pub delete_all_expected: Option<usize>,
    /// Deadline for clearing a bulk delete whose supervisor did not answer.
    pub delete_all_deadline: Option<std::time::Instant>,
}

/// A recording waiting to be deleted, with its title for the dialog's message and button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingDelete {
    /// The recording's id, as the supervisor lists it.
    pub id: String,
    /// The recording's title, shown in the dialog.
    pub title: String,
}

impl Panel {
    /// True when the accounts are idle and their last refresh is older than [`LIMITS_REFRESH`] (or has never run).
    pub fn limits_due(&self, now: Instant) -> bool {
        !self.accounts.busy
            && self
                .accounts
                .refreshed_at
                .is_none_or(|at| now.duration_since(at) >= LIMITS_REFRESH)
    }

    /// True when the near-limit check should read the accounts again: every `every`, one read at a time.
    pub fn watch_due(&self, now: Instant, every: Duration) -> bool {
        self.accounts.watch_id.is_none()
            && self
                .accounts
                .watched_at
                .is_none_or(|at| now.duration_since(at) >= every)
    }

    /// True when In this chat is on screen, in either panel.
    pub fn chat_shown(&self) -> bool {
        (self.open && self.tab == PanelTab::InChat) || self.side_chat
    }

    /// True when something that shows the transcript inventory is on screen.
    pub fn inventory_shown(&self) -> bool {
        self.chat_shown() || self.side_plan
    }

    /// True when In this chat is visible and its worker scan is due.
    pub fn workers_due(&self, now: Instant) -> bool {
        self.chat_shown()
            && !self.session.workers_loading
            && self
                .session
                .workers_loaded_at
                .is_none_or(|at| now.duration_since(at) >= WORKERS_REFRESH)
    }

    /// True when the visible inventory transcript has not been refreshed within the session interval.
    pub fn inventory_due(&self, now: Instant) -> bool {
        self.inventory_shown()
            && !self.session.inventory_loading
            && self.session.inventory_loaded_at.is_none_or(|at| {
                // A long log goes on where the last pass stopped.
                self.session.inventory.truncated || now.duration_since(at) >= SESSION_REFRESH
            })
    }
}
